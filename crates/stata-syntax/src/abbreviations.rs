//! Literal command spellings shared by syntax analysis, lint and formatting.
//! These lookups do not expand macros or change source spans.

/// Resolve a supported standalone command abbreviation. Unknown names and
/// full spellings pass through unchanged. Resolve local program names against
/// the original spelling before applying this lookup.
pub fn command(name: &str) -> &str {
    match name {
        // Legacy `for` has its own list and substitution syntax.
        "form" | "forma" => "format",
        "forv" | "forva" | "forval" | "forvalu" | "forvalue" => "forvalues",
        _ => name,
    }
}
