use std::collections::{BTreeMap, HashMap};
use std::hash::Hash;

use jiff::ToSpan;
use jiff::civil::Date;
use uuid::Uuid;

use crate::domains::accounts::entities::AccountType;
use crate::domains::accounts::services::AccountDirectory;
use crate::domains::dashboard::repositories::LedgerGroup;
use crate::domains::ledger::entities::Movement;
use crate::domains::taxonomy::services::TaxonomyDirectory;
use crate::shared::dates::DateRange;

const UNCATEGORIZED: &str = "Uncategorized";
const NO_SUBCATEGORY: &str = "No subcategory";

/// The step of the series.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Bucket {
    Day,
    /// From Monday.
    Week,
    Month,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Cashflow {
    pub income: i64,
    pub spend: i64,
    pub net: i64,
    pub transfer: i64,
    pub income_count: u64,
    pub spend_count: u64,
    pub transfer_count: u64,
    pub uncategorized_spend: i64,
    pub uncategorized_spend_count: u64,
    /// Income and spending whose other side is the Unknown account.
    pub unknown_counterpart: i64,
    pub unknown_counterpart_count: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NamedAmount {
    pub id: Option<Uuid>,
    pub name: String,
    pub parent_id: Option<Uuid>,
    pub amount: i64,
    pub count: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AccountAmount {
    pub account_id: Uuid,
    pub label: String,
    pub account_type: AccountType,
    pub amount: i64,
    pub count: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SeriesPoint {
    pub bucket_start: Date,
    pub income: i64,
    pub spend: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TypeAmount {
    pub account_type: AccountType,
    pub amount: i64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct NetWorth {
    pub opening: i64,
    pub closing: i64,
    pub change: i64,
    pub by_type: Vec<TypeAmount>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Dashboard {
    pub range: DateRange,
    pub bucket: Bucket,
    pub cashflow: Cashflow,
    pub spend_by_category: Vec<NamedAmount>,
    pub spend_by_subcategory: Vec<NamedAmount>,
    pub spend_by_account: Vec<AccountAmount>,
    pub income_by_category: Vec<NamedAmount>,
    /// One point for every bucket of the range.
    pub series: Vec<SeriesPoint>,
    pub net_worth: NetWorth,
}

impl Bucket {
    pub fn for_range(range: DateRange) -> Self {
        match range.from.duration_until(range.to).as_hours() / 24 + 1 {
            ..=45 => Self::Day,
            46..=400 => Self::Week,
            _ => Self::Month,
        }
    }

    pub fn start(self, date: Date) -> Date {
        match self {
            Self::Day => date,
            Self::Week => {
                date.saturating_sub(i64::from(date.weekday().to_monday_zero_offset()).days())
            }
            Self::Month => date.first_of_month(),
        }
    }

    fn next(self, start: Date) -> Date {
        match self {
            Self::Day => start.saturating_add(1.day()),
            Self::Week => start.saturating_add(1.week()),
            Self::Month => start.saturating_add(1.month()),
        }
    }
}

impl NetWorth {
    /// From the balances of all accounts before the first day and on the last one.
    pub(crate) fn new(
        accounts: &AccountDirectory,
        opening: &HashMap<Uuid, i64>,
        closing: &HashMap<Uuid, i64>,
    ) -> Self {
        let mut net_worth = Self::default();
        let mut by_type = BTreeMap::new();
        for account in accounts
            .iter()
            .filter(|account| account.account_type.is_instrument())
        {
            let balance = closing.get(&account.id).copied().unwrap_or(0);
            net_worth.opening += opening.get(&account.id).copied().unwrap_or(0);
            net_worth.closing += balance;
            let (_, amount) = by_type
                .entry(account.account_type.as_str())
                .or_insert((account.account_type, 0));
            *amount += balance;
        }
        net_worth.change = net_worth.closing - net_worth.opening;
        net_worth.by_type = by_type
            .into_values()
            .map(|(account_type, amount)| TypeAmount {
                account_type,
                amount,
            })
            .collect();
        net_worth
    }
}

impl Dashboard {
    pub(crate) fn new(
        range: DateRange,
        bucket: Bucket,
        groups: &[LedgerGroup],
        accounts: &AccountDirectory,
        taxonomy: &TaxonomyDirectory,
        net_worth: NetWorth,
    ) -> Self {
        let mut cashflow = Cashflow::default();
        let mut series = BTreeMap::new();
        let mut start = bucket.start(range.from);
        while start <= range.to {
            series.insert(start, (0, 0));
            let next = bucket.next(start);
            if next == start {
                break;
            }
            start = next;
        }
        let mut categories = Totals::default();
        let mut subcategories = Totals::default();
        let mut sources = Totals::default();
        let mut income_categories = Totals::default();

        for group in groups {
            let (Some(source), Some(destination)) = (
                accounts.get(group.source_account_id),
                accounts.get(group.destination_account_id),
            ) else {
                continue;
            };
            let (amount, count) = (group.amount, group.count);
            let movement = Movement::between(source.account_type, destination.account_type);
            let counterpart = match movement {
                Some(Movement::Transfer) => {
                    cashflow.transfer += amount;
                    cashflow.transfer_count += count;
                    continue;
                }
                Some(Movement::Spending) => {
                    cashflow.spend += amount;
                    cashflow.spend_count += count;
                    if let Some((_, spend)) = series.get_mut(&group.bucket_start) {
                        *spend += amount;
                    }
                    categories.add(group.category_id, amount, count);
                    match group.category_id {
                        Some(parent) => {
                            subcategories.add((parent, group.subcategory_id), amount, count);
                        }
                        None => {
                            cashflow.uncategorized_spend += amount;
                            cashflow.uncategorized_spend_count += count;
                        }
                    }
                    sources.add(source.id, amount, count);
                    destination
                }
                Some(Movement::Income) => {
                    cashflow.income += amount;
                    cashflow.income_count += count;
                    if let Some((income, _)) = series.get_mut(&group.bucket_start) {
                        *income += amount;
                    }
                    income_categories.add(group.category_id, amount, count);
                    source
                }
                None => continue,
            };
            if counterpart.account_type == AccountType::Unknown {
                cashflow.unknown_counterpart += amount;
                cashflow.unknown_counterpart_count += count;
            }
        }
        cashflow.net = cashflow.income - cashflow.spend;

        let name = |id: Option<Uuid>, missing: &str| {
            let category = id.and_then(|id| taxonomy.category(id));
            category.map_or_else(|| missing.to_owned(), |category| category.name.clone())
        };
        let by_category = |totals: Totals<Option<Uuid>>| {
            sorted(
                totals.named(|id| (*id, name(*id, UNCATEGORIZED), None)),
                |item| (item.amount, &item.name),
            )
        };
        let mut spend_by_account: Vec<AccountAmount> = Vec::new();
        for (id, (amount, count)) in sources.0 {
            if let Some(account) = accounts.get(id) {
                spend_by_account.push(AccountAmount {
                    account_id: id,
                    label: account.label.clone(),
                    account_type: account.account_type,
                    amount,
                    count,
                });
            }
        }
        Self {
            range,
            bucket,
            cashflow,
            spend_by_category: by_category(categories),
            spend_by_subcategory: sorted(
                subcategories.named(|(parent, id)| (*id, name(*id, NO_SUBCATEGORY), Some(*parent))),
                |item| (item.amount, &item.name),
            ),
            spend_by_account: sorted(spend_by_account, |item| (item.amount, &item.label)),
            income_by_category: by_category(income_categories),
            series: series
                .into_iter()
                .map(|(bucket_start, (income, spend))| SeriesPoint {
                    bucket_start,
                    income,
                    spend,
                })
                .collect(),
            net_worth,
        }
    }
}

struct Totals<K>(HashMap<K, (i64, u64)>);

impl<K> Default for Totals<K> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<K: Eq + Hash> Totals<K> {
    fn add(&mut self, key: K, amount: i64, count: u64) {
        let total = self.0.entry(key).or_default();
        total.0 += amount;
        total.1 += count;
    }

    fn named(
        self,
        describe: impl Fn(&K) -> (Option<Uuid>, String, Option<Uuid>),
    ) -> Vec<NamedAmount> {
        let items = self.0.into_iter().map(|(key, (amount, count))| {
            let (id, name, parent_id) = describe(&key);
            NamedAmount {
                id,
                name,
                parent_id,
                amount,
                count,
            }
        });
        items.collect()
    }
}

/// Largest first, then by name.
fn sorted<T>(mut items: Vec<T>, key: impl Fn(&T) -> (i64, &String)) -> Vec<T> {
    items.sort_by(|left, right| {
        let (left, right) = (key(left), key(right));
        right.0.cmp(&left.0).then_with(|| left.1.cmp(right.1))
    });
    items
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn picks_the_bucket_of_the_node_app() {
        for (from, to, bucket) in [
            (date(2024, 6, 1), date(2024, 6, 30), Bucket::Day),
            (date(2024, 1, 1), date(2024, 2, 14), Bucket::Day),
            (date(2024, 1, 1), date(2024, 2, 15), Bucket::Week),
            (date(2024, 1, 1), date(2024, 12, 31), Bucket::Week),
            (date(2020, 1, 1), date(2021, 2, 5), Bucket::Month),
        ] {
            assert_eq!(Bucket::for_range(DateRange { from, to }), bucket);
        }
    }

    #[test]
    fn weeks_start_on_monday() {
        assert_eq!(Bucket::Week.start(date(2024, 6, 5)), date(2024, 6, 3));
        assert_eq!(Bucket::Week.start(date(2024, 6, 9)), date(2024, 6, 3));
        assert_eq!(Bucket::Month.start(date(2024, 6, 5)), date(2024, 6, 1));
    }
}
