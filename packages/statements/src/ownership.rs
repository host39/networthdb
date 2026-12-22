//! Whether a statement belongs to an account. The mails of two cards can look the same.

use networthdb_core::domains::accounts::entities::{Account, TextRules};
use regex::Regex;

use crate::banks::{Annual, Variant};
use crate::text::pattern;

pub struct Owner {
    /// Only cards share their mails.
    card: Option<&'static Variant>,
    rules: TextRules,
    /// The last four digits of the account number.
    ending: Option<String>,
}

impl Owner {
    pub fn new(card: Option<&'static Variant>, account: &Account) -> Self {
        let number = account.secrets.account_number.chars();
        let digits: Vec<char> = number.filter(char::is_ascii_digit).collect();
        Self {
            card,
            rules: account.secrets.statement.clone().unwrap_or_default(),
            ending: digits
                .last_chunk::<4>()
                .map(|digits| digits.iter().collect()),
        }
    }

    pub fn is_named_in(&self, text: &str) -> bool {
        let line = joined(text, " ");
        let refused = &self.rules.text_not_contains;
        if filled(refused, " ").any(|part| line.contains(&part)) {
            return false;
        }
        let text = joined(text, "");
        // One mail for all cards of a person, and each card has a statement of its own.
        let is_annual = |card: &Variant| {
            let layout = card.layout.filter(|_| card.bank == "hdfc");
            layout.is_some_and(|layout| (layout.annual)(&line) != Annual::No)
        };
        if self.card.is_some_and(is_annual) {
            let ending = self.ending.as_deref();
            return ending.is_some_and(|ending| has_card(&text, ending));
        }
        let wanted: Vec<String> = filled(&self.rules.text_contains, "").collect();
        wanted.is_empty() || wanted.iter().any(|part| self.has(&text, part))
    }

    fn has(&self, text: &str, part: &str) -> bool {
        let ending = part.get(part.len().saturating_sub(4)..).unwrap_or_default();
        let is_ending = ending.len() == 4 && ending.bytes().all(|byte| byte.is_ascii_digit());
        let is_masked = part.contains(['x', 'X'])
            && part
                .chars()
                .all(|character| matches!(character, 'x' | 'X' | '0'..='9'));
        text.contains(part)
            || is_ending && is_masked && has_card(text, ending)
            // Without transactions, a statement of this card does not print its number.
            || is_ending
                && part.len() == 4
                && self
                    .card
                    .is_some_and(|card| (card.bank, card.name) == ("csb", "edge"))
                && !pattern!(r"(?i)Transactions-\d{4}").is_match(text)
    }
}

/// The text with every gap as `separator`, because PDFs space their words freely.
fn joined(text: &str, separator: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(separator)
}

fn filled(parts: &[String], separator: &str) -> impl Iterator<Item = String> {
    let parts = parts.iter().map(move |part| joined(part, separator));
    parts.filter(|part| !part.is_empty())
}

/// Whether the text has a card number like `XXXX XXXX XXXX 1234`.
fn has_card(text: &str, ending: &str) -> bool {
    Regex::new(&format!("(?i)X{{4,}}{ending}")).is_ok_and(|card| card.is_match(text))
}

#[cfg(test)]
mod tests {
    use networthdb_core::domains::accounts::entities::{
        Account, AccountDraft, AccountSecrets, AccountType,
    };
    use networthdb_core::{Clock, SystemClock, UserId};

    use super::*;
    use crate::banks::find;

    fn is_named(account: (&str, &str), contains: &[&str], not: &[&str], text: &str) -> bool {
        let texts = |values: &[&str]| values.iter().map(|value| (*value).to_owned()).collect();
        let now = SystemClock.now();
        let draft = AccountDraft {
            account_type: AccountType::CreditCard,
            bank: account.0.to_owned(),
            variant: Some(account.1.to_owned()),
            opening_date: SystemClock.today(),
            closing_date: None,
            secrets: AccountSecrets {
                account_number: "4000 0000 0000 1234".to_owned(),
                statement: Some(TextRules {
                    text_contains: texts(contains),
                    text_not_contains: texts(not),
                }),
                ..AccountSecrets::default()
            },
        };
        let owner = Account::new(UserId::new(uuid::Uuid::now_v7()), draft, now).expect("valid");
        let card = find(account.0, Some(account.1));
        Owner::new(card, &owner).is_named_in(text)
    }

    #[test]
    fn follows_the_text_rules() {
        let yes = ("yes", "ace");
        assert!(is_named(yes, &[], &["Gold Card"], "Silver card"));
        assert!(!is_named(yes, &[], &["Gold Card"], "A Gold\n Card"));
        assert!(is_named(yes, &["Ace Card", " "], &[], "AceCard"));
        assert!(!is_named(yes, &["Ace Card"], &[], "Another card"));
        assert!(is_named(yes, &["xxxx1234"], &[], "4000 XXXX XXXX 1234"));
        assert!(!is_named(yes, &["xxxx1234"], &[], "4000 XXXX XXXX 9999"));
    }

    #[test]
    fn knows_the_cards_of_a_shared_year_end_mail() {
        let text = "Year End Statement\nAccount Summary for the period from APR-24 to MAR-25\n";
        let card = |number| format!("{text}4000XXXXXXXX{number}");
        assert!(is_named(("hdfc", "regalia"), &[], &[], &card("1234")));
        assert!(!is_named(("hdfc", "regalia"), &[], &[], &card("9999")));
        assert!(is_named(("hdfc", "regalia"), &[], &[], "Statement"));
    }

    #[test]
    fn accepts_a_month_without_transactions() {
        let edge = ("csb", "edge");
        assert!(is_named(edge, &["1234"], &[], "Nothing happened"));
        assert!(!is_named(edge, &["1234"], &[], "Rupay Transactions - 9999"));
        assert!(is_named(edge, &["1234"], &[], "Rupay Transactions - 1234"));
    }
}
