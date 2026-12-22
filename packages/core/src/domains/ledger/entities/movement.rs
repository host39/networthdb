use crate::domains::accounts::entities::AccountType;

/// What a transaction means to its owner, from the types of its two accounts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Movement {
    Transfer,
    Spending,
    Income,
}

impl Movement {
    /// `None` when no transaction may join the two types.
    pub fn between(source: AccountType, destination: AccountType) -> Option<Self> {
        match (source.is_instrument(), destination.is_instrument()) {
            (true, true) => Some(Self::Transfer),
            (true, false) if destination.takes_spending() => Some(Self::Spending),
            (false, true) if source.gives_income() => Some(Self::Income),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_account_types() {
        use AccountType::{Bank, CreditCard, Expense, Revenue, Tumbler, Unknown};
        for (source, destination, expected) in [
            (Bank, Expense, Some(Movement::Spending)),
            (Bank, Tumbler, Some(Movement::Spending)),
            (Revenue, Bank, Some(Movement::Income)),
            (Unknown, Bank, Some(Movement::Income)),
            (Bank, CreditCard, Some(Movement::Transfer)),
            (Unknown, Unknown, None),
            (Bank, Revenue, None),
            (Expense, Bank, None),
        ] {
            assert_eq!(
                Movement::between(source, destination),
                expected,
                "{source} to {destination}"
            );
        }
    }
}
