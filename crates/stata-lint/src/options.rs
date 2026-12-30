use std::{collections::BTreeSet, fmt};

use crate::IndentWidth;

// Only exact codes for implemented rules are valid in project settings.
const RULE_CODES: &[&str] = &[
    "ST001", "ST002", "ST003", "ST004", "ST005", "ST006", "ST007", "ST008", "ST009", "ST010",
    "ST011", "ST012", "ST013", "ST014", "ST015", "ST016", "ST017", "ST018", "ST019", "ST020",
    "ST021", "ST022", "ST023", "ST024",
];

/// Maximum columns in a physical line after enabled whitespace edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineLength(usize);

impl Default for LineLength {
    fn default() -> Self {
        Self(80)
    }
}

impl LineLength {
    /// Returns `None` for zero.
    pub fn new(columns: usize) -> Option<Self> {
        (columns > 0).then_some(Self(columns))
    }

    pub fn get(self) -> usize {
        self.0
    }
}

/// How the formatter handles long commands with a literal option list.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum WrapMode {
    /// Start the option list on a new line.
    #[default]
    Structural,
    /// Fit as many complete options as possible on each line.
    Compact,
    /// Report long lines without inserting continuations.
    Report,
}

/// Shared settings. Defaults to four spaces, 80 columns and all rules enabled.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LintOptions {
    pub indent_width: IndentWidth,
    pub line_length: LineLength,
    pub wrap: WrapMode,
    ignored: BTreeSet<&'static str>,
}

impl LintOptions {
    pub fn new(indent_width: IndentWidth) -> Self {
        Self {
            indent_width,
            ..Self::default()
        }
    }

    /// Suppress a rule's findings and edits. Repeated codes have no further effect.
    pub fn ignore(&mut self, code: &str) -> Result<(), UnknownRule> {
        let rule = RULE_CODES
            .iter()
            .copied()
            .find(|&rule| rule == code)
            .ok_or_else(|| UnknownRule(code.to_owned()))?;
        self.ignored.insert(rule);
        Ok(())
    }

    pub fn is_ignored(&self, code: &str) -> bool {
        self.ignored.contains(code)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownRule(String);

impl fmt::Display for UnknownRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Unknown rule code {:?}", self.0)
    }
}

impl std::error::Error for UnknownRule {}
