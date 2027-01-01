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
    // Standalone graph commands have gaps in their accepted spellings.
    // In particular, `sca` is a scalar command here.
    match name {
        "gr" => return "graph",
        "sc" => return "scatter",
        "tw" | "two" => return "twoway",
        _ => {}
    }
    for &(full, min) in CONTIGUOUS {
        if name.len() >= min && full.starts_with(name) {
            return full;
        }
    }
    name
}

/// Match `twoway` after `graph`, where `twow` and `twowa` also work.
pub fn is_graph_twoway(name: &str) -> bool {
    name.len() >= 2 && "twoway".starts_with(name)
}

/// Match `scatter` in a twoway plot specification, including `sca`.
pub fn is_twoway_scatter(name: &str) -> bool {
    name.len() >= 2 && "scatter".starts_with(name)
}
