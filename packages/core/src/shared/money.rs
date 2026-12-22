//! Money is a whole number of minor units (paise): `12.34` is `1234`.

use crate::shared::errors::{DomainError, DomainResult};

/// The largest amount of one transaction. Keeps sums of many rows inside an `i64` and every
/// amount exact in JavaScript.
pub const MAX_AMOUNT: i64 = 1_000_000_000_000_000;

/// Reads an amount such as `1,234.5` or `-12.34`. Digits after the second decimal are cut off,
/// not rounded.
pub fn parse_amount(value: &str) -> DomainResult<i64> {
    let invalid = || DomainError::validation("Amount is not a number.").with_field("amount");
    let cleaned: String = value.trim().chars().filter(|char| *char != ',').collect();
    if cleaned.is_empty() {
        return Ok(0);
    }
    let (negative, unsigned) = match cleaned.strip_prefix('-') {
        Some(rest) => (true, rest.trim()),
        None => (false, cleaned.as_str()),
    };
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    if whole.is_empty() || !digits(whole) || !digits(fraction) {
        return Err(invalid());
    }
    let cents = fraction.bytes().chain(*b"00").take(2);
    let cents = cents.fold(0, |total, digit| total * 10 + i64::from(digit - b'0'));
    let amount = whole
        .parse::<i64>()
        .ok()
        .and_then(|whole| whole.checked_mul(100)?.checked_add(cents))
        .ok_or_else(invalid)?;
    Ok(if negative { -amount } else { amount })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_amounts_like_the_node_app() {
        for (text, expected) in [
            ("", 0),
            ("0", 0),
            ("0.00", 0),
            ("10", 1000),
            ("10.5", 1050),
            ("1,23,456.78", 12_345_678),
            ("-12.34", -1234),
            ("1.999", 199),
            ("7.", 700),
        ] {
            assert_eq!(parse_amount(text).expect(text), expected, "{text}");
        }
    }

    #[test]
    fn refuses_what_is_not_an_amount() {
        for text in ["abc", "1.2.3", "1.x", "--1", ".5", "99999999999999999999"] {
            assert!(parse_amount(text).is_err(), "{text}");
        }
    }
}
