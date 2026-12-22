use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

const MAX_TEXT: usize = 512;
/// Bounds the memory of one compiled pattern.
const MAX_PATTERN_BYTES: usize = 1 << 20;

/// Text of a rule: trimmed, never empty.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct RuleText(String);

impl RuleText {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for RuleText {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let trimmed = value.trim();
        if trimmed.is_empty() || trimmed.chars().count() > MAX_TEXT {
            return Err(format!("text must have 1 to {MAX_TEXT} characters"));
        }
        Ok(Self(trimmed.to_owned()))
    }
}

impl From<RuleText> for String {
    fn from(text: RuleText) -> Self {
        text.0
    }
}

/// A regular expression that ignores case. It runs in linear time, so it has no look-around and
/// no backreferences.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct Pattern(Regex);

impl Pattern {
    pub fn is_match(&self, text: &str) -> bool {
        self.0.is_match(text)
    }
}

impl TryFrom<String> for Pattern {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let text = RuleText::try_from(value)?;
        RegexBuilder::new(text.as_str())
            .case_insensitive(true)
            .size_limit(MAX_PATTERN_BYTES)
            .build()
            .map(Self)
            .map_err(|error| format!("invalid regex: {error}"))
    }
}

impl From<Pattern> for String {
    fn from(pattern: Pattern) -> Self {
        pattern.0.as_str().to_owned()
    }
}

impl PartialEq for Pattern {
    fn eq(&self, other: &Self) -> bool {
        self.0.as_str() == other.0.as_str()
    }
}
