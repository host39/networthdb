//! Which mails carry the statements of an account.

use jiff::ToSpan;
use jiff::civil::Date;

use crate::domains::accounts::entities::{Account, MailRules};
use crate::ports::mail_reader::Message;

/// The statement of the last month arrives after an account is closed.
const LAST_STATEMENT_MONTHS: i32 = 2;

/// The mails to look at.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MailQuery {
    pub rules: MailRules,
    /// The first day a mail can be from.
    pub since: Date,
    /// The day after the last one.
    pub until: Option<Date>,
}

impl MailQuery {
    /// The owner's rules replace those of the bank one by one. `synced` is the day up to which
    /// every mail was read before.
    pub fn new(account: &Account, bank: MailRules, synced: Option<Date>) -> Self {
        let own = account.secrets.mail.clone().unwrap_or_default();
        let choose = |own: Vec<String>, bank| if own.is_empty() { bank } else { own };
        let synced = synced.map(|day| day.saturating_sub(1.day()));
        Self {
            rules: MailRules {
                subjects: choose(own.subjects, bank.subjects),
                body_contains: choose(own.body_contains, bank.body_contains),
                from_addresses: choose(own.from_addresses, bank.from_addresses),
            },
            since: synced.map_or(account.opening_date, |day| day.max(account.opening_date)),
            until: account.closing_date.map(|day| {
                day.last_of_month()
                    .saturating_add(LAST_STATEMENT_MONTHS.months())
            }),
        }
    }

    /// Whether the headers of a mail match.
    pub fn accepts(&self, subject: &str, from: &str, date: Option<Date>) -> bool {
        // Servers and senders disagree by a day on the date of a mail.
        let since = self.since.saturating_sub(1.day());
        let is_in_time =
            date.is_some_and(|date| date >= since && self.until.is_none_or(|until| date < until));
        is_in_time && contains_any(subject, &self.rules.subjects) && self.is_sender(from)
    }

    pub fn accepts_message(&self, message: &Message) -> bool {
        self.accepts(&message.subject, &message.from, message.received)
            && !message.files.is_empty()
            && (self.rules.body_contains.is_empty()
                || contains_any(&message.body, &self.rules.body_contains))
    }

    /// An entry is an address, or the domain of one.
    fn is_sender(&self, from: &str) -> bool {
        let from = from.to_lowercase();
        self.rules.from_addresses.iter().any(|entry| {
            let entry = entry.trim().to_lowercase();
            if entry.is_empty() {
                return false;
            }
            match entry.split_once('@') {
                Some(("", domain)) => is_domain(&from, domain),
                Some(_) => from == entry,
                None => is_domain(&from, &entry),
            }
        })
    }
}

fn is_domain(address: &str, domain: &str) -> bool {
    address.rsplit_once('@').is_some_and(|(_, host)| {
        host == domain
            || host
                .strip_suffix(domain)
                .is_some_and(|parent| parent.ends_with('.'))
    })
}

fn contains_any(text: &str, parts: &[String]) -> bool {
    let text = text.to_lowercase();
    let mut parts = parts.iter().map(|part| part.trim().to_lowercase());
    parts.any(|part| !part.is_empty() && text.contains(&part))
}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;
    use jiff::civil::date;
    use uuid::Uuid;

    use super::*;
    use crate::domains::accounts::entities::{AccountDraft, AccountSecrets, AccountType};
    use crate::ports::statement_reader::NamedFile;
    use crate::shared::types::UserId;

    fn texts(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    fn query(own: Option<MailRules>, synced: Option<Date>) -> MailQuery {
        let draft = AccountDraft {
            account_type: AccountType::CreditCard,
            bank: "example".to_owned(),
            variant: None,
            opening_date: date(2024, 3, 10),
            closing_date: Some(date(2024, 9, 5)),
            secrets: AccountSecrets {
                account_number: "1234".to_owned(),
                mail: own,
                ..AccountSecrets::default()
            },
        };
        let user = UserId::new(Uuid::now_v7());
        let account = Account::new(user, draft, Timestamp::UNIX_EPOCH).expect("valid");
        let bank = MailRules {
            subjects: texts(&["Example Card Statement"]),
            body_contains: texts(&["Gold"]),
            from_addresses: texts(&["bank.example"]),
        };
        MailQuery::new(&account, bank, synced)
    }

    #[test]
    fn looks_from_the_last_sync_to_the_last_statement() {
        let first = query(None, None);
        assert_eq!(first.since, date(2024, 3, 10));
        assert_eq!(first.until, Some(date(2024, 11, 30)));
        assert_eq!(query(None, Some(date(2024, 6, 2))).since, date(2024, 6, 1));
        assert_eq!(query(None, Some(date(2024, 1, 1))).since, first.since);
    }

    #[test]
    fn matches_the_headers() {
        let subject = "Your EXAMPLE card statement for June";
        let day = Some(date(2024, 7, 2));
        let bank = query(None, None);
        let sender = "statements@bank.example";
        assert!(bank.accepts(subject, sender, day));
        assert!(!bank.accepts(subject, "", day));
        assert!(!bank.accepts("Offers", sender, day));
        assert!(!bank.accepts(subject, sender, None));
        assert!(!bank.accepts(subject, sender, Some(date(2024, 3, 8))));
        assert!(!bank.accepts(subject, sender, Some(date(2024, 11, 30))));

        let own = query(
            Some(MailRules {
                from_addresses: texts(&["bank.example", "cards@other.example", ""]),
                ..MailRules::default()
            }),
            None,
        );
        for (from, is_accepted) in [
            ("info@bank.example", true),
            ("info@mail.bank.example", true),
            ("cards@other.example", true),
            ("info@other.example", false),
            ("info@notbank.example", false),
            ("info@bank.example.net", false),
        ] {
            assert_eq!(own.accepts(subject, from, day), is_accepted, "{from}");
        }
    }

    #[test]
    fn matches_the_text_and_wants_a_file() {
        let bank = query(None, None);
        let mut message = Message {
            subject: "Example Card Statement".to_owned(),
            from: "statements@bank.example".to_owned(),
            sent: Some(date(2024, 7, 2)),
            received: Some(date(2024, 7, 2)),
            body: "For your gold card".to_owned(),
            files: vec![NamedFile {
                name: "statement.pdf".to_owned(),
                content: Vec::new(),
            }],
        };
        assert!(bank.accepts_message(&message));
        message.body = "For your silver card".to_owned();
        assert!(!bank.accepts_message(&message));
        message.body = "gold".to_owned();
        message.files.clear();
        assert!(!bank.accepts_message(&message));
    }
}
