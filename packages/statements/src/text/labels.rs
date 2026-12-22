use std::collections::HashMap;
use std::ops::Range;
use std::sync::{LazyLock, Mutex, PoisonError};

use regex::Regex;

use crate::text::window;

/// Labels sit on the first page.
const LABEL_AREA: usize = 4000;

/// Matches a label in extracted text, where a letter can come twice or stand apart from the next
/// one (`P aaymentt Due`).
pub fn label_pattern(label: &'static str) -> Regex {
    static PATTERNS: LazyLock<Mutex<HashMap<&'static str, Regex>>> = LazyLock::new(Mutex::default);
    let mut patterns = PATTERNS.lock().unwrap_or_else(PoisonError::into_inner);
    patterns
        .entry(label)
        .or_insert_with(|| {
            let words: Vec<String> = label.split_whitespace().map(word_pattern).collect();
            Regex::new(&format!("(?i){}", words.join(r"\s+"))).expect("a valid pattern")
        })
        .clone()
}

fn word_pattern(word: &str) -> String {
    if word.chars().all(|letter| letter.is_ascii_alphabetic()) {
        let letters: Vec<String> = word.chars().map(|letter| format!("{letter}+")).collect();
        letters.join(r"\s*")
    } else {
        regex::escape(word)
    }
}

pub fn find_label(text: &str, label: &'static str) -> Option<Range<usize>> {
    label_pattern(label)
        .find(window(text, 0, LABEL_AREA))
        .map(|found| found.range())
}

/// At most `length` bytes after the label.
pub fn after_label<'a>(text: &'a str, label: &'static str, length: usize) -> Option<&'a str> {
    find_label(text, label).map(|found| window(text, found.end, length))
}

/// What follows the label on its own line.
pub fn rest_of_label_line<'a>(text: &'a str, label: &'static str) -> Option<&'a str> {
    let found = find_label(text, label)?;
    text[found.end..].split('\n').next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_labels_with_doubled_and_spread_letters() {
        for text in [
            "Payment Due Date",
            "PAYMENT  DUE\nDATE",
            "P aymentt Due D ate",
        ] {
            assert_eq!(
                find_label(text, "Payment Due Date"),
                Some(0..text.len()),
                "{text}"
            );
        }
        assert_eq!(find_label("Payment Date", "Payment Due Date"), None);
        assert_eq!(rest_of_label_line("GST No: 12\n13", "GST No:"), Some(" 12"));
    }
}
