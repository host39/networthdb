use regex::Regex;

use crate::text::pattern;

/// An amount in minor units and where it starts in its line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Found {
    pub amount: i64,
    pub position: usize,
}

/// Which numbers count as amounts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Numbers {
    Any,
    /// Only numbers with decimals, which leaves out reward points and page numbers.
    Decimal,
}

impl Numbers {
    /// Extracted text shows the rupee sign as `r` or `C`.
    fn pattern(self) -> &'static Regex {
        match self {
            Self::Any => pattern!(
                r"(?i)(?:\(?\s*(?:Rs\.?|INR|₹|[rC])\s*)?(-?,?\d[\d,]*(?:\.\d+)?|\.\d+)\s*(?:Cr|Dr)?\s*\)?"
            ),
            Self::Decimal => pattern!(
                r"(?i)(?:\(?\s*(?:Rs\.?|INR|₹|[rC])\s*)?(-?,?\d[\d,]*\.\d+|\.\d+)\s*(?:Cr|Dr)?\s*\)?"
            ),
        }
    }
}

/// Reads one amount. A separate `Cr` makes it negative and a separate `Dr` positive, since the
/// balance of a card is what its owner owes. Joined to the number, as in `590.60CR`, the mark
/// says nothing about the sign.
pub fn parse_amount(value: &str) -> Option<i64> {
    let mut rest = value.trim();
    let mut negative = false;
    if let Some(inner) = rest
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
    {
        negative = true;
        rest = inner.trim();
    }
    if let Some(sign) = pattern!(r"(?i)^(?:Rs\.?|INR|₹|[rC])\s*").find(rest) {
        rest = rest[sign.end()..].trim();
    }
    if let Some(positive) = rest.strip_prefix('-') {
        negative = true;
        rest = positive.trim();
    }
    let digits = rest.replace(',', "");
    let amount = minor_units(&digits)?;
    let signed = if negative { -amount } else { amount };
    if pattern!(r"(?i)\bCr\b").is_match(value) {
        Some(-signed.abs())
    } else if pattern!(r"(?i)\bDr\b").is_match(value) {
        Some(signed.abs())
    } else {
        Some(signed)
    }
}

/// The number that `text` starts with, rounded to two decimals.
fn minor_units(text: &str) -> Option<i64> {
    let number = pattern!(r"^(\d*)(?:\.(\d*))?").captures(text)?;
    let whole = &number[1];
    let decimals = number.get(2).map_or("", |decimals| decimals.as_str());
    if whole.is_empty() && decimals.is_empty() {
        return None;
    }
    let whole: i64 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    let digit = |index: usize| {
        decimals
            .as_bytes()
            .get(index)
            .map_or(0, |digit| i64::from(digit - b'0'))
    };
    let cents = digit(0) * 10 + digit(1) + i64::from(digit(2) >= 5);
    whole.checked_mul(100)?.checked_add(cents)
}

pub fn amounts_in(line: &str, numbers: Numbers) -> Vec<Found> {
    numbers
        .pattern()
        .find_iter(line)
        .filter(|found| !is_glyph_code(line, found.start()))
        .filter_map(|found| {
            Some(Found {
                amount: parse_amount(found.as_str())?,
                position: found.start(),
            })
        })
        .collect()
}

pub fn first_amount(text: &str) -> Option<i64> {
    amounts_in(text, Numbers::Any)
        .first()
        .map(|found| found.amount)
}

/// `(cid:12)` stands for a character that the font of the file does not name.
fn is_glyph_code(line: &str, index: usize) -> bool {
    pattern!(r"(?i)\(cid:\d+\)")
        .find_iter(line)
        .any(|code| code.range().contains(&index))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_ways_banks_print_amounts() {
        for (text, amount) in [
            ("Rs. 1,234.50", 123_450),
            ("C5,618.00", 561_800),
            ("r 8,824.11 CR", -882_411),
            ("590.60CR", 59_060),
            ("(12.00)", -1200),
            ("-1,001.30 Dr", 100_130),
            (".5", 50),
            ("C-99.99", -9999),
            ("905", 90_500),
            ("0.999", 100),
        ] {
            assert_eq!(parse_amount(text), Some(amount), "{text}");
        }
        for text in ["", "abc", "Rs.", "99999999999999999999"] {
            assert_eq!(parse_amount(text), None, "{text}");
        }
    }

    #[test]
    fn leaves_out_glyph_codes_and_points() {
        let amounts = |numbers| -> Vec<i64> {
            amounts_in("(cid:12) 40 Rs. 10.00 Dr", numbers)
                .into_iter()
                .map(|found| found.amount)
                .collect()
        };
        assert_eq!(amounts(Numbers::Any), [4000, 1000]);
        assert_eq!(amounts(Numbers::Decimal), [1000]);
    }
}
