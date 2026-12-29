#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefixKind {
    Quietly,
    Noisily,
    Capture,
    By,
    Bysort,
}

impl PrefixKind {
    pub(crate) fn from_word(word: &str) -> Option<Self> {
        match word {
            "by" => Some(Self::By),
            _ if word.len() >= 3 && "bysort".starts_with(word) => Some(Self::Bysort),
            _ if word.len() >= 3 && "quietly".starts_with(word) => Some(Self::Quietly),
            _ if word.len() >= 3 && "capture".starts_with(word) => Some(Self::Capture),
            _ if "noisily".starts_with(word) => Some(Self::Noisily),
            _ => None,
        }
    }
}
