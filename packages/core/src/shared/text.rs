use crate::shared::errors::{DomainError, DomainResult};

/// Trims `value` and checks its length in characters.
pub fn required(value: &str, field: &str, max: usize, message: &str) -> DomainResult<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > max {
        return Err(DomainError::validation(message)
            .with_field(field)
            .with_context("max", max));
    }
    Ok(trimmed.to_owned())
}

/// Like [`required`], with a blank value as `None`.
pub fn optional(
    value: Option<&str>,
    field: &str,
    max: usize,
    message: &str,
) -> DomainResult<Option<String>> {
    match value.map(str::trim) {
        None | Some("") => Ok(None),
        Some(text) => required(text, field, max, message).map(Some),
    }
}
