use jiff::ToSpan;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::shared::errors::{DomainError, DomainResult};

/// An inclusive range of days.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DateRange {
    pub from: Date,
    pub to: Date,
}

impl DateRange {
    /// `None` when both ends are missing, which means all dates. One end alone is an error.
    pub fn optional(from: Option<Date>, to: Option<Date>) -> DomainResult<Option<Self>> {
        match (from, to) {
            (None, None) => Ok(None),
            (Some(from), Some(to)) if from <= to => Ok(Some(Self { from, to })),
            _ => Err(DomainError::validation("Date range is invalid.").with_field("from")),
        }
    }

    pub fn contains(self, date: Date) -> bool {
        (self.from..=self.to).contains(&date)
    }

    pub fn overlaps(self, other: Self) -> bool {
        self.from <= other.to && other.from <= self.to
    }
}

pub fn day_before(date: Date) -> Date {
    date.saturating_sub(1.day())
}

pub fn day_after(date: Date) -> Date {
    date.saturating_add(1.day())
}
