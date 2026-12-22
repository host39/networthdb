//! Text with its place, which tells the columns of a table apart.

/// Words that belong together: a word of a PDF or the cell of a sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// A line of a page or the row of a sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// How far below the top it is; only differences matter.
    pub top: f64,
    /// From left to right.
    pub pieces: Vec<Piece>,
}

impl Line {
    pub fn text(&self) -> String {
        let words: Vec<&str> = self
            .pieces
            .iter()
            .flat_map(|piece| piece.text.split_whitespace())
            .collect();
        words.join(" ")
    }
}

/// The text of all pages, with an empty line between them.
pub fn text(pages: &[Vec<Line>]) -> String {
    let pages: Vec<String> = pages
        .iter()
        .map(|lines| lines.iter().map(Line::text).collect::<Vec<_>>().join("\n"))
        .collect();
    pages.join("\n\n")
}

/// Text in a font of one width: a page for the tests that shows its columns.
#[cfg(test)]
pub fn page(text: &str) -> Vec<Line> {
    let lines = text.split('\n').enumerate().map(|(row, line)| {
        let pieces = crate::text::pattern!(r"\S+").find_iter(line).map(|word| {
            let start = line[..word.start()].chars().count();
            Piece {
                start: start as f64,
                end: (start + word.as_str().chars().count()) as f64,
                text: word.as_str().to_owned(),
            }
        });
        Line {
            top: row as f64,
            pieces: pieces.collect(),
        }
    });
    lines.filter(|line| !line.pieces.is_empty()).collect()
}
