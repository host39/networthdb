//! Which days the statements of an account cover, and whether the balances around a gap agree.

use std::collections::BTreeSet;

use jiff::ToSpan;
use jiff::civil::Date;

use crate::domains::statements::entities::Statement;
use crate::domains::statements::period::{Period, months_in};
use crate::shared::dates::{DateRange, day_after, day_before};

/// Statements that follow each other without a day between them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Segment {
    pub range: DateRange,
    pub approximate: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Gap {
    pub range: DateRange,
    /// Whether the balance before the gap is the balance after it. `None` when one is unknown.
    pub balances_match: Option<bool>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BalanceStatus {
    /// The month has no statement and the balances around it agree.
    Matched,
    /// The month has no statement and money moved in it.
    Mismatched,
    /// The month has a statement, whose balance does not continue the one next to it.
    Discontinuity,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BalanceGap {
    /// The first day of the month.
    pub month: Date,
    pub status: BalanceStatus,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Coverage {
    pub segments: Vec<Segment>,
    pub gaps: Vec<Gap>,
    /// The first day of every month with a statement.
    pub months: Vec<Date>,
    pub balance_gaps: Vec<BalanceGap>,
}

impl Coverage {
    /// Balances agree when they differ by `tolerance` minor units at most.
    pub fn new(statements: &[Statement], tolerance: i64) -> Self {
        let agree =
            |closing: i64, opening: i64| closing.abs_diff(opening) <= tolerance.unsigned_abs();
        let segments = segments(statements);
        let gaps = segments
            .windows(2)
            .map(|pair| {
                let range = DateRange {
                    from: day_after(pair[0].range.to),
                    to: day_before(pair[1].range.from),
                };
                let (closing, opening) = balances_around(statements, range);
                Gap {
                    range,
                    balances_match: closing.zip(opening).map(|(left, right)| agree(left, right)),
                }
            })
            .collect();
        let mut months: BTreeSet<Date> = annual_months(statements).collect();
        months.extend(monthly(statements).iter().map(|(month, _)| *month));
        Self {
            segments,
            gaps,
            months: months.into_iter().collect(),
            balance_gaps: balance_gaps(statements, agree),
        }
    }
}

fn segments(statements: &[Statement]) -> Vec<Segment> {
    let mut ordered = Vec::new();
    for statement in statements {
        let ranges = match &statement.annual_months {
            Some(months) => months
                .iter()
                .filter_map(|&month| {
                    let from = statement.range.from.max(month);
                    let to = statement
                        .range
                        .to
                        .min(day_before(month.saturating_add(1.month())));
                    (from <= to).then_some(DateRange { from, to })
                })
                .collect(),
            None => vec![statement.range],
        };
        ordered.extend(ranges.into_iter().map(|range| Segment {
            range,
            approximate: statement.approximate,
        }));
    }
    ordered.sort_by_key(|segment| segment.range.from);
    let mut segments: Vec<Segment> = Vec::new();
    for segment in ordered {
        match segments.last_mut() {
            Some(last) if segment.range.from <= day_after(last.range.to) => {
                last.range.to = last.range.to.max(segment.range.to);
                last.approximate |= segment.approximate;
            }
            _ => segments.push(segment),
        }
    }
    segments
}

/// The closing balance before `gap` and the opening balance after it: of the statement that
/// touches the gap, else of the nearest monthly one.
fn balances_around(statements: &[Statement], gap: DateRange) -> (Option<i64>, Option<i64>) {
    let touching =
        |found: Option<&Statement>, balance: fn(&Statement) -> Option<i64>| found.and_then(balance);
    let monthlies = || statements.iter().filter(|item| !item.period.is_annual());
    let closing: fn(&Statement) -> Option<i64> = |statement| statement.closing_balance;
    let opening: fn(&Statement) -> Option<i64> = |statement| statement.opening_balance;

    let before = statements
        .iter()
        .find(|item| item.range.to == day_before(gap.from));
    let after = statements
        .iter()
        .find(|item| item.range.from == day_after(gap.to));
    (
        touching(before, closing).or_else(|| {
            let nearest = monthlies().filter(|item| item.range.to < gap.from);
            touching(nearest.max_by_key(|item| item.range.to), closing)
        }),
        touching(after, opening).or_else(|| {
            let nearest = monthlies().filter(|item| item.range.from > gap.to);
            touching(nearest.min_by_key(|item| item.range.from), opening)
        }),
    )
}

fn balance_gaps(statements: &[Statement], agree: impl Fn(i64, i64) -> bool) -> Vec<BalanceGap> {
    let annual: BTreeSet<Date> = annual_months(statements).collect();
    let mut gaps = Vec::new();
    for pair in monthly(statements).windows(2) {
        let [(month, previous), (next_month, next)] = pair else {
            continue;
        };
        let Some((closing, opening)) = previous.closing_balance.zip(next.opening_balance) else {
            continue;
        };
        let agree = agree(closing, opening);
        let between: Vec<Date> = months_in(DateRange {
            from: month.saturating_add(1.month()),
            to: day_before(*next_month),
        })
        .collect();
        if between.is_empty() && !agree {
            gaps.extend([*month, *next_month].map(|month| BalanceGap {
                month,
                status: BalanceStatus::Discontinuity,
            }));
        }
        let missing = between.into_iter().filter(|month| !annual.contains(month));
        gaps.extend(missing.map(|month| BalanceGap {
            month,
            status: if agree {
                BalanceStatus::Matched
            } else {
                BalanceStatus::Mismatched
            },
        }));
    }
    gaps
}

fn monthly(statements: &[Statement]) -> Vec<(Date, &Statement)> {
    let mut monthly: Vec<(Date, &Statement)> = statements
        .iter()
        .filter_map(|statement| match statement.period {
            Period::Month(month) => Some((month, statement)),
            _ => None,
        })
        .collect();
    monthly.sort_by_key(|(month, _)| *month);
    monthly
}

fn annual_months(statements: &[Statement]) -> impl Iterator<Item = Date> {
    statements
        .iter()
        .filter(|statement| statement.period.is_annual())
        .flat_map(|statement| {
            statement
                .annual_months
                .clone()
                .unwrap_or_else(|| months_in(statement.range).collect())
        })
}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;
    use jiff::civil::date;
    use uuid::Uuid;

    use super::*;
    use crate::shared::types::UserId;

    fn statement(period: &str, opening: Option<i64>, closing: Option<i64>) -> Statement {
        let user = UserId::new(Uuid::from_u128(1));
        let period = period.parse().expect(period);
        Statement {
            opening_balance: opening,
            closing_balance: closing,
            ..Statement::new(user, Uuid::from_u128(2), period, Timestamp::UNIX_EPOCH)
        }
    }

    fn range(from: Date, to: Date) -> DateRange {
        DateRange { from, to }
    }

    #[test]
    fn joins_statements_that_follow_each_other() {
        let exact = Statement {
            range: range(date(2024, 1, 5), date(2024, 1, 31)),
            approximate: false,
            ..statement("2024-01", Some(0), Some(500))
        };
        let coverage = Coverage::new(
            &[
                statement("2024-05", Some(520), None),
                exact,
                statement("2024-02", None, None),
            ],
            21,
        );
        assert_eq!(
            coverage.segments,
            [
                Segment {
                    range: range(date(2024, 1, 5), date(2024, 2, 29)),
                    approximate: true,
                },
                Segment {
                    range: range(date(2024, 5, 1), date(2024, 5, 31)),
                    approximate: true,
                },
            ]
        );
        // February has no closing balance and January is not next to the gap.
        assert_eq!(
            coverage.gaps,
            [Gap {
                range: range(date(2024, 3, 1), date(2024, 4, 30)),
                balances_match: None,
            }]
        );
        let months = [date(2024, 1, 1), date(2024, 2, 1), date(2024, 5, 1)];
        assert_eq!(coverage.months, months);
    }

    #[test]
    fn compares_balances_around_missing_months() {
        for (opening, tolerance, matched) in [(521, 21, true), (522, 21, false), (600, 100, true)] {
            let statements = [
                statement("2024-01", None, Some(500)),
                statement("2024-04", Some(opening), None),
            ];
            let coverage = Coverage::new(&statements, tolerance);
            assert_eq!(coverage.gaps[0].balances_match, Some(matched));
            let status = if matched {
                BalanceStatus::Matched
            } else {
                BalanceStatus::Mismatched
            };
            let expected = [2, 3].map(|month| BalanceGap {
                month: date(2024, month, 1),
                status,
            });
            assert_eq!(coverage.balance_gaps, expected);
        }
    }

    #[test]
    fn marks_both_months_of_a_discontinuity() {
        let statements = [
            statement("2024-01", None, Some(500)),
            statement("2024-02", Some(900), None),
        ];
        let expected = [1, 2].map(|month| BalanceGap {
            month: date(2024, month, 1),
            status: BalanceStatus::Discontinuity,
        });
        assert_eq!(Coverage::new(&statements, 21).balance_gaps, expected);
    }

    #[test]
    fn annual_statements_cover_their_months() {
        let statements = [
            statement("2023-12", None, Some(500)),
            statement("FY23-2024", None, None),
            statement("2024-05", Some(900), None),
        ];
        let coverage = Coverage::new(&statements, 21);
        assert_eq!(coverage.months.len(), 13);
        // Only April is in no statement.
        assert_eq!(
            coverage.balance_gaps,
            [BalanceGap {
                month: date(2024, 4, 1),
                status: BalanceStatus::Mismatched,
            }]
        );
        // The nearest monthly statement stands in for the annual one without balances.
        assert_eq!(coverage.gaps[0].balances_match, Some(false));
    }
}
