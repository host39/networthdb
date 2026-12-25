use networthdb_core::DomainError;

/// Why a file could not be opened.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(
    any(target_os = "linux", target_os = "android"),
    derive(serde::Deserialize, serde::Serialize)
)]
pub enum FileError {
    /// It has a password and none of the known ones opens it.
    Password,
    Broken,
    Csv(usize),
    TooLarge,
    /// The balances in it say something else than its transactions.
    Contradiction,
}

impl From<FileError> for DomainError {
    fn from(error: FileError) -> Self {
        if let FileError::Csv(row) = error {
            return Self::validation(format!("Row {row}: CSV quoting is invalid."))
                .with_field("file")
                .with_context("row", row);
        }
        Self::validation(match error {
            FileError::Password => "None of the account's passwords opens this file.",
            FileError::Broken | FileError::Csv(_) => "This file could not be read.",
            FileError::TooLarge => "This file holds more than a statement would.",
            FileError::Contradiction => {
                "The transactions in this file do not add up to its balances, so none was taken over."
            }
        })
        .with_field("file")
    }
}

/// Tries to open a file without a password, then with each of them.
pub fn with_passwords<T>(
    passwords: &[String],
    open: impl Fn(&str) -> Result<T, FileError>,
) -> Result<T, FileError> {
    std::iter::once("")
        .chain(passwords.iter().map(String::as_str))
        .map(open)
        .find(|result| !matches!(result, Err(FileError::Password)))
        .unwrap_or(Err(FileError::Password))
}
