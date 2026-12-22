//! Finds dates and amounts in the text of a statement, which keeps only the order of its lines.

pub mod amounts;
pub mod clean;
pub mod dates;
pub mod labels;
pub mod tables;

/// Builds a pattern once and keeps it.
macro_rules! pattern {
    ($pattern:expr) => {{
        static PATTERN: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new($pattern).expect("a valid pattern"));
        &*PATTERN
    }};
}
pub(crate) use pattern;

/// At most `length` bytes from `start`, cut where characters begin.
pub fn window(text: &str, start: usize, length: usize) -> &str {
    let start = text.floor_char_boundary(start);
    &text[start..text.floor_char_boundary(start.saturating_add(length))]
}

/// At most `length` bytes that end at `end`.
pub fn window_before(text: &str, end: usize, length: usize) -> &str {
    let end = text.floor_char_boundary(end);
    &text[text.floor_char_boundary(end.saturating_sub(length))..end]
}

/// The lines that are not blank, without the space around them.
pub fn filled_lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty())
}
