use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Instrument accounts are the owner's own. System accounts stand for the other side of income
/// and spending; every owner has one of each.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountType {
    Bank,
    CreditCard,
    Loan,
    Stocks,
    Bonds,
    MutualFunds,
    Unknown,
    Revenue,
    Expense,
    Tumbler,
}

impl AccountType {
    pub const INSTRUMENTS: [Self; 6] = [
        Self::Bank,
        Self::CreditCard,
        Self::Loan,
        Self::Stocks,
        Self::Bonds,
        Self::MutualFunds,
    ];
    pub const SYSTEM: [Self; 4] = [Self::Unknown, Self::Revenue, Self::Expense, Self::Tumbler];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bank => "bank",
            Self::CreditCard => "credit_card",
            Self::Loan => "loan",
            Self::Stocks => "stocks",
            Self::Bonds => "bonds",
            Self::MutualFunds => "mutual_funds",
            Self::Unknown => "unknown",
            Self::Revenue => "revenue",
            Self::Expense => "expense",
            Self::Tumbler => "tumbler",
        }
    }

    pub fn is_system(self) -> bool {
        Self::SYSTEM.contains(&self)
    }

    pub fn is_instrument(self) -> bool {
        !self.is_system()
    }

    pub fn has_statements(self) -> bool {
        matches!(self, Self::Bank | Self::CreditCard)
    }

    /// Money that leaves an instrument account for this type is spending.
    pub fn takes_spending(self) -> bool {
        matches!(self, Self::Unknown | Self::Expense | Self::Tumbler)
    }

    /// Money that enters an instrument account from this type is income.
    pub fn gives_income(self) -> bool {
        matches!(self, Self::Unknown | Self::Revenue | Self::Tumbler)
    }

    pub(crate) fn system_label(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::Revenue => "Revenue",
            Self::Expense => "Expense",
            Self::Tumbler => "Tumbler",
            _ => self.as_str(),
        }
    }
}

impl fmt::Display for AccountType {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for AccountType {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::INSTRUMENTS
            .into_iter()
            .chain(Self::SYSTEM)
            .find(|kind| kind.as_str() == value)
            .ok_or_else(|| value.to_owned())
    }
}
