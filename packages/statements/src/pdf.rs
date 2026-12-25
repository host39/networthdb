//! The text of a PDF, line by line. A PDF only says where each character goes, so the lines come
//! from the positions.

use hayro_interpret::font::{Glyph, GlyphRun, PositionedGlyph};
use hayro_interpret::hayro_cmap::BfString;
use hayro_interpret::hayro_syntax::content::TypedIter;
use hayro_interpret::hayro_syntax::content::ops::TypedInstruction;
use hayro_interpret::hayro_syntax::object::Name;
use hayro_interpret::hayro_syntax::object::dict::keys::{FORM, RESOURCES, SUBTYPE};
use hayro_interpret::hayro_syntax::page::Resources;
use hayro_interpret::hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use hayro_interpret::kurbo::{Affine, BezPath, Point, Rect};
use hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, RenderContent, SoftMask, interpret_page,
};

use crate::error::{FileError, with_passwords};
use crate::grid::{Line, Piece};

const MAX_PAGES: usize = 500;
const MAX_OPERATIONS: usize = 2_000_000;
const MAX_FORMS: usize = 4096;
const MAX_FORM_DEPTH: usize = 16;
/// How far apart two baselines of one line can be, in points.
const LINE_HEIGHT: f64 = 2.0;
/// The gaps between two characters of a word, as parts of the font size.
const WORD_GAP: std::ops::Range<f64> = -0.2..0.102;
/// Glyphs are 1000 units high.
const UNITS: f64 = 1000.0;

/// The lines of every page.
pub fn pages(content: &[u8], passwords: &[String]) -> Result<Vec<Vec<Line>>, FileError> {
    read_pages(
        content,
        passwords,
        WorkBudget {
            operations: MAX_OPERATIONS,
            forms: MAX_FORMS,
        },
    )
}

fn read_pages(
    content: &[u8],
    passwords: &[String],
    mut budget: WorkBudget,
) -> Result<Vec<Vec<Line>>, FileError> {
    let pdf = with_passwords(passwords, |password| {
        Pdf::new_with_password(content.to_vec(), password).map_err(|error| match error {
            LoadPdfError::Decryption(DecryptionError::PasswordProtected) => FileError::Password,
            _ => FileError::Broken,
        })
    })?;
    let pages = pdf.pages();
    if pages.len() > MAX_PAGES {
        return Err(FileError::TooLarge);
    }
    let cache = InterpreterCache::new();
    let pages: Vec<Vec<Line>> = pages
        .iter()
        .map(|page| {
            budget.check(page.typed_operations(), page.resources(), 0)?;
            let bounds = page.media_box();
            let mut context = Context::new(
                Affine::IDENTITY,
                Rect::new(bounds.x0, bounds.y0, bounds.x1, bounds.y1),
                &cache,
                pdf.xref(),
                InterpreterSettings {
                    render_content: RenderContent::PAGE,
                    ..InterpreterSettings::default()
                },
            );
            let mut words = Words::default();
            interpret_page(page, &mut context, &mut words);
            Ok(words.lines())
        })
        .collect::<Result<_, FileError>>()?;
    // What is left of a damaged file, or a scan.
    if pages.iter().all(Vec::is_empty) {
        return Err(FileError::Broken);
    }
    Ok(pages)
}

struct WorkBudget {
    operations: usize,
    forms: usize,
}

impl WorkBudget {
    fn check(
        &mut self,
        mut operations: TypedIter<'_>,
        resources: &Resources<'_>,
        depth: usize,
    ) -> Result<(), FileError> {
        while let Some(operation) = operations.next() {
            self.operations = self.operations.checked_sub(1).ok_or(FileError::Broken)?;
            let TypedInstruction::XObject(name) = operation else {
                continue;
            };
            let Some(stream) = resources.get_x_object(name.0) else {
                continue;
            };
            let dict = stream.dict();
            if dict
                .get::<Name<'_>>(SUBTYPE)
                .is_some_and(|kind| kind.as_ref() == FORM)
            {
                // Count every invocation, even when it would be invisible or draw no glyphs.
                self.forms = self.forms.checked_sub(1).ok_or(FileError::Broken)?;
                if depth == MAX_FORM_DEPTH {
                    return Err(FileError::Broken);
                }
                let content = stream.decoded_data().map_err(|_| FileError::Broken)?;
                let local = dict.get(RESOURCES).map(Resources::new);
                self.check(
                    TypedIter::new(&content),
                    local.as_ref().unwrap_or(resources),
                    depth + 1,
                )?;
            }
        }
        Ok(())
    }
}

/// Characters that stand next to each other in one font, up to a space.
struct Word {
    start: Point,
    end: Point,
    size: f64,
    font: Option<u128>,
    text: String,
}

#[derive(Default)]
struct Words(Vec<Word>);

impl Words {
    fn add(&mut self, glyph: &PositionedGlyph<'_>, place: Affine) {
        let (advance, font) = match &**glyph {
            Glyph::Outline(outline) => (
                outline.advance_width(),
                Some(outline.identifier().font_key()),
            ),
            Glyph::Type3(glyph) => (glyph.advance_width(), None),
        };
        let place = place * glyph.transform();
        let start = place * Point::ZERO;
        let end = place * Point::new(advance.unwrap_or_default().into(), 0.0);
        let size = (place * Point::new(0.0, UNITS)).distance(start);
        let text = character(glyph);
        if let Some(word) = self.0.last_mut()
            && word.font == font
            && (word.size - size).abs() < 0.1
            && (word.end.y - start.y).abs() < size / 4.0
            && !word.text.ends_with(char::is_whitespace)
            && WORD_GAP.contains(&((start.x - word.end.x) / size))
        {
            word.text.push_str(&text);
            word.end = end;
        } else {
            self.0.push(Word {
                start,
                end,
                size,
                font,
                text,
            });
        }
    }

    fn lines(mut self) -> Vec<Line> {
        self.0.retain(|word| !word.text.trim().is_empty());
        self.0
            .sort_by(|left, right| right.start.y.total_cmp(&left.start.y));
        self.0
            .chunk_by_mut(same_line)
            .map(|line| {
                line.sort_by(|left, right| left.start.x.total_cmp(&right.start.x));
                Line {
                    top: -line[0].start.y,
                    pieces: line
                        .iter()
                        .map(|word| Piece {
                            start: word.start.x,
                            end: word.end.x,
                            text: word.text.trim().to_owned(),
                        })
                        .collect(),
                }
            })
            .collect()
    }
}

fn same_line(above: &Word, below: &Word) -> bool {
    above.start.y - below.start.y <= LINE_HEIGHT
}

fn character(glyph: &PositionedGlyph<'_>) -> String {
    let text = match glyph.as_unicode() {
        Some(BfString::Char(char)) => char.to_string(),
        Some(BfString::String(text)) => text,
        // The rupee sign often has no name, and then its code in the font is a letter.
        None => char::from_u32(glyph.char_code())
            .filter(|char| !char.is_control())
            .map(String::from)
            .unwrap_or_default(),
    };
    match text.as_str() {
        "\u{fb00}" => "ff".to_owned(),
        "\u{fb01}" => "fi".to_owned(),
        "\u{fb02}" => "fl".to_owned(),
        "\u{fb03}" => "ffi".to_owned(),
        "\u{fb04}" => "ffl".to_owned(),
        _ => text,
    }
}

impl<'a> Device<'a> for Words {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        let first = run.glyphs().first();
        let start = first.map(|glyph| props.transform * glyph.transform() * Point::ZERO);
        // Text with an outline is drawn twice, first filled and then stroked.
        let is_outline = matches!(mode, DrawMode::Stroke(_))
            && self.0.iter().rev().any(|word| Some(word.start) == start);
        if !is_outline {
            for glyph in run.glyphs() {
                self.add(glyph, props.transform);
            }
        }
    }

    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_pdf_past_its_operation_budget() {
        let statement = include_bytes!("../tests/fixtures/files/onecard.pdf");
        let passwords = ["example".to_owned()];
        assert!(pages(statement, &passwords).is_ok());
        let budget = WorkBudget {
            operations: 10,
            forms: MAX_FORMS,
        };
        assert!(matches!(
            read_pages(statement, &passwords, budget),
            Err(FileError::Broken)
        ));
    }
}
