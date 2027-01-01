//! Literal command spellings shared by syntax analysis, lint and formatting.
//! These lookups do not expand macros or change source spans.

// Only use a minimum length when all intermediate spellings are valid.
// In particular, legacy `for` is separate from both `format` and `forvalues`.
const CONTIGUOUS: &[(&str, usize)] = &[
    ("assert", 2),
    ("correlate", 3),
    ("count", 3),
    ("describe", 1),
    ("display", 2),
    ("format", 4),
    ("forvalues", 4),
    ("generate", 1),
    ("global", 3),
    ("input", 3),
    ("list", 1),
    ("local", 3),
    ("matrix", 3),
    ("program", 2),
    ("regress", 3),
    ("rename", 3),
    ("scalar", 3),
    ("summarize", 2),
    ("tabulate", 2),
];

/// Resolve a supported standalone command abbreviation. Unknown names and
/// full spellings pass through unchanged. Resolve local program names against
/// the original spelling before applying this lookup.
pub fn command(name: &str) -> &str {
    for &(full, min) in CONTIGUOUS {
        if name.len() >= min && full.starts_with(name) {
            return full;
        }
    }
    name
}
