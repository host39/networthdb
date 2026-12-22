use jiff::civil::{Date, date};
use networthdb_core::shared::dates::DateRange;

use crate::text::labels::{after_label, find_label, rest_of_label_line};
use crate::text::{pattern, window, window_before};

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];
/// The first page, where the dates of a statement are.
pub const DATE_AREA: usize = 4000;
/// How far a date can be from the word that joins it to the other one.
const JOINER_REACH: usize = 80;

/// The first and last day of a statement, as far as its text says.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Span {
    pub from: Option<Date>,
    pub to: Option<Date>,
}

impl Span {
    pub fn new(from: Date, to: Date) -> Self {
        Self {
            from: Some(from),
            to: Some(to),
        }
    }

    pub fn until(to: Option<Date>) -> Self {
        Self { from: None, to }
    }

    /// `None` unless both ends are known.
    pub fn complete(self) -> Option<Self> {
        (self.from.is_some() && self.to.is_some()).then_some(self)
    }
}

/// The number of a month by its full name.
pub fn month_by_name(name: &str) -> Option<i8> {
    let name = name.to_ascii_lowercase();
    let index = MONTHS.iter().position(|month| *month == name)?;
    i8::try_from(index + 1).ok()
}

fn month_by_name_or_short(name: &str) -> Option<i8> {
    let name = name.to_ascii_lowercase();
    let index = MONTHS
        .iter()
        .position(|month| *month == name || month[..3] == name)?;
    i8::try_from(index + 1).ok()
}

/// Reads a text that is one date, with the day before the month, the name of the month first or the
/// year first.
pub fn parse_date(value: &str) -> Option<Date> {
    let value = value.trim();
    let value = value.strip_suffix(',').unwrap_or(value);
    let numeric = pattern!(
        r"^(\d{1,2})/(\d{1,2})/(\d{4}|\d{2})$|^(\d{1,2})-(\d{1,2})-(\d{4}|\d{2})$|^(\d{1,2})\.(\d{1,2})\.(\d{4}|\d{2})$"
    );
    let short = pattern!(
        r"^(\d{1,2})/([A-Za-z]{3})/(\d{4}|\d{2})$|^(\d{1,2})-([A-Za-z]{3})-(\d{4}|\d{2})$|^(\d{1,2}) ([A-Za-z]{3}),? '?(\d{2})$"
    );
    let long = pattern!(r"^(\d{1,2}) ([A-Za-z]+),? (\d{4})$");
    let month_first = pattern!(r"^([A-Za-z]+) (\d{1,2}), (\d{4})$");
    let year_first = pattern!(r"^(\d{4})[/-](\d{1,2})[/-](\d{1,2})$");
    let (day, month, year) = if let Some(parts) = year_first.captures(value) {
        let (_, [year, month, day]) = parts.extract();
        (day, month.parse().ok()?, year)
    } else if let Some(parts) = numeric.captures(value) {
        let (_, [day, month, year]) = parts.extract();
        (day, month.parse().ok()?, year)
    } else if let Some(parts) = short.captures(value).or_else(|| long.captures(value)) {
        let (_, [day, month, year]) = parts.extract();
        (day, month_by_name_or_short(month)?, year)
    } else {
        let parts = month_first.captures(value)?;
        let (_, [month, day, year]) = parts.extract();
        (day, month_by_name(month)?, year)
    };
    let year: i16 = match (year.len(), year.parse().ok()?) {
        (2, year @ 0..50) => 2000 + year,
        (2, year) => 1900 + year,
        (_, year @ 100..) => year,
        _ => return None,
    };
    Date::new(year, month, day.parse().ok()?).ok()
}

/// Workbooks count days from the end of 1899.
pub fn serial_day(value: &str) -> Option<Date> {
    let days: f64 = value.parse().ok()?;
    if !(20_000.0..80_000.0).contains(&days) {
        return None;
    }
    let day = date(1899, 12, 30).checked_add(jiff::Span::new().days(days as i64));
    day.ok()
}

/// Every range of days in the text, such as `From : 01/05/2024 To : 31/05/2024`.
pub fn ranges_in(text: &str) -> Vec<DateRange> {
    const DAY: &str = r"\d{1,2}[/.-]\d{1,2}[/.-](?:\d{4}|\d{2})|\d{4}[/-]\d{2}[/-]\d{2}|\d{1,2}[ /-][A-Za-z]{3,9},?[ /-]'?(?:\d{4}|\d{2})|[A-Za-z]{3,9} \d{1,2}, \d{4}";
    pattern!(&format!(
        r"(?i)\b({DAY})\s*(?:to|till|and|end|-|\u{{2013}})\s*(?:date)?\s*:?\s*({DAY})\b"
    ))
    .captures_iter(text)
    .filter_map(|range| {
        let (from, to) = (parse_date(&range[1])?, parse_date(&range[2])?);
        (from <= to).then_some(DateRange { from, to })
    })
    .collect()
}

/// Every date in the text. A day split in two, as in `1 6-Mar-2024`, counts as one.
fn dates_in(text: &str) -> Vec<Date> {
    let joined = pattern!(r"(?i)(\d)\s+(\d-[A-Za-z]{3}-\d{4})").replace_all(text, "$1$2");
    pattern!(
        r"(?i)\d{1,2}/\d{1,2}/\d{4}|\d{1,2}-\d{1,2}-\d{4}|\d{1,2}/[A-Za-z]{3}/\d{4}|\d{1,2}-[A-Za-z]{3}-\d{4}|\d{1,2}\s+[A-Za-z]{3,9},?\s+\d{4}|[A-Za-z]+\s+\d{1,2},?\s+\d{4}"
    )
    .find_iter(&joined)
    .filter_map(|found| parse_date(found.as_str()))
    .collect()
}

fn first_date(text: &str) -> Option<Date> {
    dates_in(text).first().copied()
}

/// The dates next to the joiner on each side of it.
fn around(left: &str, right: &str) -> Span {
    Span {
        from: dates_in(left).last().copied(),
        to: first_date(right),
    }
}

/// The last date of a range such as `1 May 2024 to 31 May 2024`, or the only date.
fn end_date(text: &str) -> Option<Date> {
    [" to ", " - ", " To "]
        .into_iter()
        .filter_map(|joiner| text.split_once(joiner))
        .find_map(|(_, right)| first_date(right))
        .or_else(|| first_date(text))
}

/// The date on the line of the label.
pub fn date_on_label_line(text: &str, label: &'static str) -> Option<Date> {
    let rest = rest_of_label_line(text, label)?;
    [" to ", " - ", " To "]
        .into_iter()
        .filter_map(|joiner| rest.split_once(joiner))
        .find_map(|(left, right)| around(left, right).complete())
        .map_or_else(|| first_date(rest), |span| span.to)
}

/// The date on the line of the label, else the first one on the lines below it.
pub fn date_after_label(text: &str, label: &'static str) -> Option<Date> {
    if let Some(found) = rest_of_label_line(text, label).and_then(end_date) {
        return Some(found);
    }
    let below = window(text, find_label(text, label)?.end, DATE_AREA);
    let below = below.split_once('\n').map_or(below, |(_, below)| below);
    below.split('\n').find_map(first_date)
}

/// The range just after the label, with `joiner` between its dates.
pub fn range_after_label(text: &str, label: &'static str, joiner: &str) -> Span {
    after_label(text, label, 300)
        .and_then(|rest| rest.split_once(joiner))
        .map(|(left, right)| around(left, right))
        .unwrap_or_default()
}

/// The first range in the text, with `joiner` between its dates.
pub fn first_range(text: &str, joiner: &str) -> Option<Span> {
    text.match_indices(joiner).find_map(|(start, _)| {
        around(
            window_before(text, start, JOINER_REACH),
            window(text, start + joiner.len(), JOINER_REACH),
        )
        .complete()
    })
}

/// The first range near `context`, before or after it.
pub fn range_near(text: &str, context: &str, joiner: &str) -> Option<Span> {
    let page = window(text, 0, DATE_AREA);
    let contexts = regex::RegexBuilder::new(&regex::escape(context))
        .case_insensitive(true)
        .build()
        .expect("a valid pattern");
    contexts.find_iter(page).find_map(|found| {
        let start = found.start().saturating_sub(250);
        let end = found.end() + 500;
        first_range(window(page, start, end - start), joiner)
    })
}

/// The day that ends a period of one month starts the next one the day after.
pub fn month_before(end: Date) -> Date {
    let previous = date(end.year(), end.month(), 1).saturating_sub(jiff::Span::new().months(1));
    let day = end.day().min(previous.days_in_month());
    date(previous.year(), previous.month(), day).saturating_add(jiff::Span::new().days(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_ways_banks_print_dates() {
        let expected = Some(date(2024, 5, 6));
        for text in [
            "06/05/2024",
            "6/5/24",
            "06-05-2024",
            "06-05-24",
            "06/MAY/2024",
            "06/May/24",
            "06 May, 2024,",
            "06 May 2024",
            "06 May 24",
            "May 6, 2024",
            "06-May-2024",
            "06-MAY-24",
            "06.05.2024",
            "6 May '24",
            "2024/05/06",
            "2024-05-06",
        ] {
            assert_eq!(parse_date(text), expected, "{text}");
        }
        assert_eq!(parse_date("16 September, 2021"), Some(date(2021, 9, 16)));
        assert_eq!(parse_date("01/01/50"), Some(date(1950, 1, 1)));
        for text in [
            "",
            "31/02/2024",
            "06/13/2024",
            "06/05/0024",
            "06  May 2024",
            "May",
        ] {
            assert_eq!(parse_date(text), None, "{text}");
        }
    }

    #[test]
    fn finds_ranges_and_single_dates() {
        let expected = Span::new(date(2024, 5, 17), date(2024, 6, 16));
        let text = "Statement Period : 17 May, 2024 to 16 Jun, 2024\nStatement Date\n\n16/06/2024";
        assert_eq!(
            range_after_label(text, "Statement Period :", " to "),
            expected
        );
        assert_eq!(range_near(text, "statement date", " to "), Some(expected));
        assert_eq!(first_range(text, " - "), None);
        assert_eq!(date_after_label(text, "Statement Date"), expected.to);
        assert_eq!(date_on_label_line(text, "Statement Date"), None);
        assert_eq!(first_date("1 6-Jun-2024"), expected.to);
    }

    #[test]
    fn finds_every_range() {
        let expected = DateRange {
            from: date(2024, 5, 1),
            to: date(2024, 5, 31),
        };
        for text in [
            "Statement From : 01/05/2024 To : 31/05/2024",
            "from 1 May 2024 to 31 May 2024",
            "01-05-24 to 31-05-24",
            "between 01-05-2024 and 31-05-2024",
            "Start Date 1 May 2024\nEnd Date 31 May 2024",
            "01 May, 2024 - 31 May, 2024",
            "May 1, 2024 to May 31, 2024",
        ] {
            assert_eq!(ranges_in(text), [expected], "{text}");
        }
        assert_eq!(ranges_in("01/05/2024 31/05/2024"), []);
        assert_eq!(ranges_in("31/05/2024 to 01/05/2024"), []);
    }

    #[test]
    fn reads_the_days_of_workbooks() {
        assert_eq!(serial_day("45413"), Some(date(2024, 5, 1)));
        assert_eq!(serial_day("45413.75"), Some(date(2024, 5, 1)));
        assert_eq!(serial_day("12"), None);
        assert_eq!(serial_day("412200000001"), None);
    }

    #[test]
    fn estimates_the_first_day() {
        assert_eq!(month_before(date(2024, 3, 16)), date(2024, 2, 17));
        assert_eq!(month_before(date(2024, 3, 31)), date(2024, 3, 1));
    }
}
