//! Finds the headings of a table and which column a piece of text stands in.

use crate::grid::{Line, Piece};
use crate::text::pattern;

/// Headings can take several lines.
const HEADING_LINES: usize = 3;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Date,
    /// The day the money counts from, for a table that has no other date.
    ValueDate,
    Description,
    Reference,
    Debit,
    Credit,
    /// One column for both directions.
    Amount,
    /// `Cr` or `Dr` in a column of its own.
    Mark,
    Balance,
    Other,
}

#[derive(Clone, Debug)]
pub struct Columns(Vec<Column>);

#[derive(Clone, Copy, Debug)]
struct Column {
    kind: Kind,
    start: f64,
    end: f64,
}

/// Where a piece stands.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Place {
    pub kind: Kind,
    /// Its number from the left.
    pub column: usize,
    /// It is right below the heading, and not just near it.
    pub is_below: bool,
}

impl Kind {
    const ALL: [(&'static str, Self); 10] = [
        ("amount", Self::Amount),
        ("mark", Self::Mark),
        ("value", Self::ValueDate),
        ("other", Self::Other),
        ("reference", Self::Reference),
        ("date", Self::Date),
        ("debit", Self::Debit),
        ("credit", Self::Credit),
        ("balance", Self::Balance),
        ("description", Self::Description),
    ];

    pub fn is_money(self) -> bool {
        matches!(
            self,
            Self::Debit | Self::Credit | Self::Amount | Self::Balance
        )
    }
}

impl Columns {
    /// The columns of a heading that starts on the first of the lines, and how many lines it has.
    pub fn find(lines: &[Line]) -> Option<(Self, usize)> {
        let mut columns = Vec::new();
        let mut found = None;
        for (index, line) in lines.iter().take(HEADING_LINES).enumerate() {
            // A row of the table can use the words of a heading, but it has numbers.
            // Only the days that the statement covers can stand in a heading.
            let text = line.text();
            let text = pattern!(r"(?i)\bfrom\s+\S+\s+to\s+\S+").replace(&text, "");
            if text.contains(|char: char| char.is_ascii_digit()) {
                break;
            }
            let more = headings(line);
            if more.is_empty() {
                break;
            }
            columns.extend(more);
            let table = Self(columns.clone()).checked();
            let has_balance = |table: &Self| table.has(Kind::Balance);
            if let Some(table) = table
                && (found.is_none() || has_balance(&table))
            {
                let is_whole = has_balance(&table);
                found = Some((table, index + 1));
                if is_whole {
                    break;
                }
            }
        }
        // A title above the headings can use the same words, as `Transaction Details` does.
        let is_title = |line: &Line| !headings(line).iter().any(|column| column.kind.is_money());
        found.filter(|(_, count)| {
            *count == 1 || !is_title(&lines[0]) || Self::find(&lines[1..]).is_none()
        })
    }

    /// `None` when the columns are not those of a list of transactions.
    fn checked(mut self) -> Option<Self> {
        if self.has(Kind::Debit) && self.has(Kind::Credit) {
            // The second line of `Withdrawal Amount`.
            self.0.retain(|column| column.kind != Kind::Amount);
        }
        let has_amount = self.has(Kind::Amount) || self.has(Kind::Debit) && self.has(Kind::Credit);
        let has_date = self.has(Kind::Date) || self.has(Kind::ValueDate);
        if !has_date || !has_amount || !self.has(Kind::Description) {
            return None;
        }
        if !self.has(Kind::Date) {
            for column in &mut self.0 {
                if column.kind == Kind::ValueDate {
                    column.kind = Kind::Date;
                }
            }
        }
        self.0
            .sort_by(|left, right| left.start.total_cmp(&right.start));
        Some(self)
    }

    pub fn has(&self, kind: Kind) -> bool {
        self.0.iter().any(|column| column.kind == kind)
    }

    /// The column whose heading the piece stands below, else the nearest one that is no further
    /// than the piece is long.
    pub fn of(&self, piece: &Piece) -> Option<Place> {
        let distance = |column: &Column| (column.start - piece.end).max(piece.start - column.end);
        self.0
            .iter()
            .enumerate()
            .map(|(index, column)| (index, column.kind, distance(column)))
            .min_by(|left, right| left.2.total_cmp(&right.2))
            .filter(|(_, _, distance)| *distance < piece.end - piece.start)
            .map(|(column, kind, distance)| Place {
                kind,
                column,
                is_below: distance < 0.0,
            })
    }

    /// Whether text that starts here belongs to the description, whose heading is often shorter
    /// than the text below it and sometimes in the middle of it.
    pub fn describes(&self, piece: &Piece) -> bool {
        self.0.iter().enumerate().any(|(index, column)| {
            let left = index
                .checked_sub(1)
                .map_or(f64::MIN, |left| self.0[left].end);
            let right = self.0.get(index + 1).map_or(f64::MAX, |right| right.start);
            column.kind == Kind::Description && (left..right).contains(&piece.start)
        })
    }
}

fn headings(line: &Line) -> Vec<Column> {
    let pattern = pattern!(concat!(
        r"(?i)(?P<amount>withdrawals?\s*\(dr\.?\)\s*/\s*deposits?\s*\(cr\.?\))",
        r"|(?P<mark>(?:type\s*\(?\s*)?\b(?:dr|cr|debit|credit)\s*/\s*(?:dr|cr|debit|credit)\b\)?|billingamountsign|\btxn\s+type\b)",
        r"|(?P<value>\bvalue\s*(?:date|dat|dt)\b\.?)",
        r"|(?P<other>\bs(?:r|l|rl)?\.?\s*no\b\.?|#|\bbranch(?:\s+code)?\b|\binit\.?\s*br\b|\bsol\b|\bmode\b",
        r"|\bmerchant\s+category\b|\bspends\s+area\b|\breward\s*(?:points?|s)?(?:\s+header)?\b|\bsource\s+(?:currency|amt\b\.?)|\bintl\.?\s*amount\b|\btransaction\s+type\b|\bprimary\s*/\s*add-?on\s+customer\s+name\b)",
        r"|(?P<reference>\b(?:chqno|chq|cheque|inst(?:rument)?|voucher|ref)\b\.?\s*(?:(?:no|number|id|details)\b\.?)?(?:\s*/\s*(?:chq|cheque|ref)\b\.?\s*(?:(?:no|number)\b\.?)?)?|\breference\s+(?:no|number)\b\.?|\b(?:tran|transaction|serial)\s+(?:id|number)\b)",
        r"|(?P<date>\b(?:(?:txn|tran|trans|transaction|post|posting)\.?\s*)?date\b(?:\s*&\s*time)?)",
        r"|(?P<debit>\b(?:debits?|withdrawals?|dr)\b(?:\s*\(?(?:amount|amt)\b\.?\)?)?(?:\s*\([^)]*\))?)",
        r"|(?P<credit>\b(?:credits?|deposits?|cr)\b(?:\s*\(?(?:amount|amt)\b\.?\)?)?(?:\s*\([^)]*\))?)",
        r"|(?P<balance>\b(?:closing\s+|running\s+|available\s+)?bal(?:ance)?\b\.?(?:\s*\([^)]*\))?)",
        r"|(?P<description>\b(?:(?:transaction|tran|txn)\.?\s+)?(?:narration|description|particulars?|details?|remarks?|reference|memo)\b)",
    ));
    // The amount alone comes last: most headings above have the word in them.
    let amount = pattern!(r"(?i)\b(?:amount|amt)\b\.?(?:\s*\([^)]*\))?");
    let mut text = String::new();
    let mut ranges = Vec::new();
    for piece in &line.pieces {
        if !text.is_empty() {
            text.push(' ');
        }
        let start = text.len();
        text.push_str(&piece.text);
        ranges.push((start..text.len(), piece));
    }
    let mut columns: Vec<Column> = Vec::new();
    let mut used = vec![false; ranges.len()];
    let mut add = |kind: Kind, found: std::ops::Range<usize>| {
        let touched: Vec<usize> = (0..ranges.len())
            .filter(|index| {
                ranges[*index].0.start < found.end && found.start < ranges[*index].0.end
            })
            .collect();
        // One cell is one column, whatever else it says.
        if touched.iter().any(|index| used[*index]) {
            return;
        }
        if let (Some(first), Some(last)) = (touched.first(), touched.last()) {
            columns.push(Column {
                kind,
                start: ranges[*first].1.start,
                end: ranges[*last].1.end,
            });
        }
        for index in touched {
            used[index] = true;
        }
    };
    for found in pattern.captures_iter(&text) {
        let kind = Kind::ALL
            .into_iter()
            .find_map(|(name, kind)| found.name(name).map(|part| (kind, part.range())));
        if let Some((kind, range)) = kind {
            add(kind, range);
        }
    }
    for found in amount.find_iter(&text) {
        add(Kind::Amount, found.range());
    }
    columns
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::page;

    fn kinds(text: &str) -> Option<(Vec<Kind>, usize)> {
        let (columns, lines) = Columns::find(&page(text))?;
        Some((columns.0.iter().map(|column| column.kind).collect(), lines))
    }

    #[test]
    fn knows_the_headings_of_indian_banks() {
        use Kind::*;
        for (text, expected) in [
            (
                "Txn Date  Value Date  Description  Ref No./Cheque No.  Branch Code  Debit  Credit  Balance",
                vec![
                    Date,
                    ValueDate,
                    Description,
                    Reference,
                    Other,
                    Debit,
                    Credit,
                    Balance,
                ],
            ),
            (
                "Date Transaction Reference Ref.No./Chq.No. Credit Debit Balance",
                vec![Date, Description, Reference, Credit, Debit, Balance],
            ),
            (
                "Date  Narration  Chq./Ref.No.  Value Dt  Withdrawal Amt.  Deposit Amt.  Closing Balance",
                vec![
                    Date,
                    Description,
                    Reference,
                    ValueDate,
                    Debit,
                    Credit,
                    Balance,
                ],
            ),
            (
                "S No.  Value Date  Transaction Date  Cheque Number  Transaction Remarks  Withdrawal Amount (INR )  Deposit Amount (INR )  Balance (INR )",
                vec![
                    Other,
                    ValueDate,
                    Date,
                    Reference,
                    Description,
                    Debit,
                    Credit,
                    Balance,
                ],
            ),
            (
                "Tran Date  Chq No  Particulars  Debit  Credit  Balance  Init. Br",
                vec![Date, Reference, Description, Debit, Credit, Balance, Other],
            ),
            (
                "SRL NO  Tran Date  CHQNO  PARTICULARS  DR  CR  BAL  SOL",
                vec![
                    Other,
                    Date,
                    Reference,
                    Description,
                    Debit,
                    Credit,
                    Balance,
                    Other,
                ],
            ),
            (
                "Date  Narration  Chq/Ref No.  Withdrawal (Dr)/ Deposit (Cr)  Balance",
                vec![Date, Description, Reference, Amount, Balance],
            ),
            (
                "Sl. No.  Transaction Date  Value Date  Description  Chq / Ref No.  Amount  Dr / Cr  Balance  Dr / Cr",
                vec![
                    Other,
                    Date,
                    ValueDate,
                    Description,
                    Reference,
                    Amount,
                    Mark,
                    Balance,
                    Mark,
                ],
            ),
            (
                "TRAN DATE  VALUE DATE  NARRATION  CHQ.NO.  WITHDRAWAL(DR)  DEPOSIT(CR)  BALANCE(INR)",
                vec![
                    Date,
                    ValueDate,
                    Description,
                    Reference,
                    Debit,
                    Credit,
                    Balance,
                ],
            ),
            (
                "Transaction Date  Cheque Number  Withdrawal  Deposit  Balance  Narration",
                vec![Date, Reference, Debit, Credit, Balance, Description],
            ),
            (
                "S.NO  Date  Tran Id  Remarks  Withdrawals  Deposits  Balance",
                vec![Other, Date, Reference, Description, Debit, Credit, Balance],
            ),
            (
                "Value Date  Details  Debit  Credit  Balance",
                vec![Date, Description, Debit, Credit, Balance],
            ),
            (
                "DATE  TRANSACTION DETAILS  MERCHANT CATEGORY  AMOUNT (Rs.)",
                vec![Date, Description, Other, Amount],
            ),
        ] {
            assert_eq!(kinds(text), Some((expected, 1)), "{text}");
        }
    }

    #[test]
    fn reads_headings_over_several_lines() {
        let text = "                       Withdrawal   Deposit
Date     Particulars     Amount     Amount    Balance
01/05/24 Balance";
        let (found, lines) = kinds(text).expect("a heading");
        assert_eq!(lines, 2);
        assert!(!found.contains(&Kind::Amount));
        assert!(found.contains(&Kind::Balance));
    }

    #[test]
    fn keeps_headings_apart_that_stand_close() {
        let text = "Txn    Value  Description  Ref No./Cheque  Debit  Credit  Balance
Date   Date                No.";
        let (found, lines) = kinds(text).expect("a heading");
        assert_eq!(lines, 2);
        assert!(found.contains(&Kind::Debit));
    }

    #[test]
    fn leaves_out_a_title_above_the_headings() {
        let lines = page("Transaction Details\nDate  Description  Debit  Credit  Balance");
        assert!(Columns::find(&lines).is_none());
        assert!(Columns::find(&lines[1..]).is_some());
    }

    #[test]
    fn leaves_other_tables_alone() {
        for text in [
            "Opening Balance  Dr Count  Cr Count  Debits  Credits  Closing Bal",
            "Date  Amount  Balance",
            "01/05/2024 Description Debit Credit Balance",
            "Account Statement",
        ] {
            assert_eq!(kinds(text), None, "{text}");
        }
    }

    #[test]
    fn finds_the_column_of_a_piece() {
        let lines = page(
            "Date        Narration              Debit     Credit    Balance
01/05/2024  Long words of a shop  10,000.00             1,00,000.00",
        );
        let (columns, _) = Columns::find(&lines).expect("a heading");
        let pieces = &lines[1].pieces;
        let kind = |index: usize| columns.of(&pieces[index]).map(|place| place.kind);
        assert_eq!(kind(0), Some(Kind::Date));
        assert!(columns.describes(&pieces[5]));
        assert_eq!(kind(6), Some(Kind::Debit));
        assert_eq!(kind(7), Some(Kind::Balance));
    }
}
