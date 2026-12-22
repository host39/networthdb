use crate::banks::Direction;
use crate::grid::{Line, Piece};
use crate::text::amounts::parse_amount;
use crate::text::pattern;

/// An amount as it is printed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Money {
    /// Below zero only when it has a minus or stands in brackets.
    pub amount: i64,
    pub mark: Option<Direction>,
}

impl Money {
    /// The balance of an account: `Dr` is what its owner owes.
    pub fn balance(self) -> i64 {
        match self.mark {
            Some(Direction::Debit) => -self.amount.abs(),
            _ => self.amount,
        }
    }

    /// Money in or out, when the amount says it by itself.
    pub fn change(self) -> Option<i64> {
        self.mark.map(|mark| mark.change(self.amount))
    }
}

/// Reads a text that is one amount, such as `₹ 1,234.50 Cr` or `(10.00)`.
pub fn money(text: &str) -> Option<Money> {
    let parts = pattern!(
        r"(?i)^(?:₹|`|Rs\.?|INR)?\s*(?P<minus>[(-])?\s*\+?\s*(?:₹|Rs\.?|INR)?\s*(?P<number>\d[\d,]*(?:\.\d+)?|\.\d+)(?P<after>-)?\)?\s*\(?(?P<mark>[CD]R?\.?)?\)?$"
    )
    .captures(text.trim())?;
    let amount = parse_amount(&parts["number"])?;
    let is_negative = parts.name("minus").or(parts.name("after")).is_some();
    Some(Money {
        amount: if is_negative { -amount } else { amount },
        mark: parts.name("mark").map(|mark| mark_of(mark.as_str())),
    })
}

fn mark_of(text: &str) -> Direction {
    Direction::from_mark(Some(text))
}

/// Puts a currency before an amount and `Cr` or `Dr` after it into the piece of the amount.
pub fn joined(line: &Line) -> Line {
    let mut pieces: Vec<Piece> = Vec::new();
    for piece in &line.pieces {
        let is_mark = pattern!(r"(?i)^\(?(?:[CD]R\.?|[CD])\)?$").is_match(&piece.text);
        let last = pieces.last_mut();
        match last {
            Some(last)
                if is_mark && money(&last.text).is_some_and(|money| money.mark.is_none()) =>
            {
                last.text = format!("{} {}", last.text, piece.text);
            }
            Some(last)
                if pattern!(r"(?i)^(?:₹|`|Rs\.?|INR)$").is_match(&last.text)
                    && money(&piece.text).is_some() =>
            {
                *last = piece.clone();
            }
            _ => pieces.push(piece.clone()),
        }
    }
    Line {
        top: line.top,
        pieces,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::page;

    #[test]
    fn reads_the_ways_banks_print_money() {
        for (text, amount, mark) in [
            ("1,234.50", 123_450, None),
            ("₹1,00,000.00Cr.", 10_000_000, Some(Direction::Credit)),
            ("INR 10.00 Dr", 1000, Some(Direction::Debit)),
            ("(10.00)", -1000, None),
            ("- 10.00", -1000, None),
            ("-₹10.00", -1000, None),
            ("10.00 (Dr)", 1000, Some(Direction::Debit)),
            (".11", 11, None),
            ("250", 25_000, None),
            ("250.00 D", 25_000, Some(Direction::Debit)),
        ] {
            assert_eq!(money(text), Some(Money { amount, mark }), "{text}");
        }
        for text in ["", "-", "01/05/2024", "UPI/12", "12 SHOP", "Cr"] {
            assert_eq!(money(text), None, "{text}");
        }
    }

    #[test]
    fn joins_an_amount_with_its_currency_and_mark() {
        let line = joined(&page("SHOP ₹ 10.00 Cr Dr")[0]);
        let texts: Vec<&str> = line.pieces.iter().map(|piece| &*piece.text).collect();
        assert_eq!(texts, ["SHOP", "10.00 Cr", "Dr"]);
    }
}
