use std::fmt;
use std::str::FromStr;

use jiff::ToSpan;
use jiff::civil::{Date, date};
use serde::{Deserialize, Serialize};

use crate::shared::dates::{DateRange, day_before};

const FISCAL_YEAR_START: i8 = 4;

/// What one statement is for. Fiscal years run from April to March.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(try_from = "String", into = "String")]
pub enum Period {
    /// The first day of the month.
    Month(Date),
    CalendarYear(i16),
    /// The year it ends in.
    FiscalYear(i16),
}

/// How the years of an account's statements are cut.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum YearLayout {
    Calendar,
    Fiscal,
}

impl Period {
    /// The month that a statement covers which was made on `date`: the one before.
    pub fn arriving_on(date: Date) -> Self {
        Self::Month(date.first_of_month().saturating_sub(1.month()))
    }

    /// The fiscal year with the most months of the range, the first one when two have as many.
    pub fn fiscal_year_of(range: DateRange) -> Self {
        let mut years: Vec<(Self, usize)> = Vec::new();
        for month in months_in(range) {
            let year = YearLayout::Fiscal.year_of(month);
            match years.last_mut() {
                Some((last, months)) if *last == year => *months += 1,
                _ => years.push((year, 1)),
            }
        }
        years
            .iter()
            .rev()
            .max_by_key(|(_, months)| *months)
            .map_or_else(|| YearLayout::Fiscal.year_of(range.from), |(year, _)| *year)
    }

    pub fn is_annual(self) -> bool {
        !matches!(self, Self::Month(_))
    }

    /// The days it covers when the statement does not say.
    pub fn range(self) -> DateRange {
        let (from, months) = match self {
            Self::Month(start) => (start, 1),
            Self::CalendarYear(year) => (date(year, 1, 1), 12),
            Self::FiscalYear(end) => (date(end - 1, FISCAL_YEAR_START, 1), 12),
        };
        DateRange {
            from,
            to: day_before(from.saturating_add(months.months())),
        }
    }
}

impl YearLayout {
    pub fn year_of(self, month: Date) -> Period {
        match self {
            Self::Calendar => Period::CalendarYear(month.year()),
            Self::Fiscal if month.month() >= FISCAL_YEAR_START => {
                Period::FiscalYear(month.year() + 1)
            }
            Self::Fiscal => Period::FiscalYear(month.year()),
        }
    }
}

impl fmt::Display for Period {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Month(start) => write!(formatter, "{}", start.strftime("%Y-%m")),
            Self::CalendarYear(year) => write!(formatter, "{year:04}"),
            Self::FiscalYear(end) => write!(formatter, "FY{:02}-{end:04}", (end - 1) % 100),
        }
    }
}

impl From<Period> for String {
    fn from(period: Period) -> Self {
        period.to_string()
    }
}

impl TryFrom<String> for Period {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl FromStr for Period {
    type Err = String;

    /// Reads `2024-06`, `2024` and `FY24-2025`.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let year = |text: &str| {
            let digits = text.len() == 4 && text.bytes().all(|byte| byte.is_ascii_digit());
            text.parse().ok().filter(|year| digits && *year > 0)
        };
        let period = match value.split_once('-') {
            None => year(value).map(Self::CalendarYear),
            Some((start, end)) if start.starts_with("FY") => year(end).map(Self::FiscalYear),
            Some(_) => format!("{value}-01").parse().ok().map(Self::Month),
        };
        // Printing it back refuses what only looks like a period, such as `FY20-2025`.
        period
            .filter(|period| period.to_string() == value)
            .ok_or_else(|| value.to_owned())
    }
}

/// The first day of every month from the one of `from` to the one of `to`.
pub fn months_in(range: DateRange) -> impl Iterator<Item = Date> {
    range
        .from
        .first_of_month()
        .series(1.month())
        .take_while(move |month| *month <= range.to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_prints_periods() {
        for (text, from, to) in [
            ("2024-02", date(2024, 2, 1), date(2024, 2, 29)),
            ("2024", date(2024, 1, 1), date(2024, 12, 31)),
            ("FY24-2025", date(2024, 4, 1), date(2025, 3, 31)),
            ("FY99-2000", date(1999, 4, 1), date(2000, 3, 31)),
        ] {
            let period: Period = text.parse().expect(text);
            assert_eq!(period.to_string(), text);
            assert_eq!(period.range(), DateRange { from, to });
        }
    }

    #[test]
    fn refuses_other_text() {
        for text in [
            "",
            "24",
            "2024-13",
            "2024-1",
            "FY20-2025",
            "FY24",
            "2024-06-01",
        ] {
            assert!(text.parse::<Period>().is_err(), "{text}");
        }
    }

    #[test]
    fn names_a_range_after_the_fiscal_year_it_fills_most() {
        for (from, to, year) in [
            (date(2024, 3, 17), date(2025, 3, 16), "FY24-2025"),
            (date(2024, 1, 1), date(2024, 12, 31), "FY24-2025"),
            (date(2024, 1, 1), date(2024, 6, 30), "FY23-2024"),
        ] {
            assert_eq!(
                Period::fiscal_year_of(DateRange { from, to }).to_string(),
                year
            );
        }
    }

    #[test]
    fn puts_months_in_years_like_the_node_app() {
        for (month, year) in [
            (date(2024, 1, 1), "FY23-2024"),
            (date(2024, 4, 1), "FY24-2025"),
        ] {
            assert_eq!(YearLayout::Fiscal.year_of(month).to_string(), year);
            assert_eq!(YearLayout::Calendar.year_of(month).to_string(), "2024");
        }
    }
}
