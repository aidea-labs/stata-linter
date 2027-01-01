//! Apply safe whitespace edits and wrap long Stata estimation commands in memory.
//!
//! Version 0.2 uses the matching stata-lint and stata-syntax 0.2 libraries.
//! Public lint types re-exported by this crate must come from the same version.

mod wrap;

use std::{borrow::Cow, fmt};

use stata_lint::{Diagnostic, Finding, Severity, lint_for_formatting};
pub use stata_lint::{IndentWidth, LineLength, LintOptions, WrapMode};
use stata_syntax::{TokenKind, commands_from_tokens, lex};

/// A failed format never returns partial output. Keep the original source.
#[derive(Debug)]
pub enum FormatError {
    /// At least one error was found. Includes visible errors and warnings in
    /// source order, with original byte offsets. May be empty if all were ignored.
    Syntax(Vec<Diagnostic<Cow<'static, str>>>),
    /// The proposed edits failed a safety or consistency check.
    UnsafeEdit,
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Syntax(_) => "Cannot format Stata source with syntax errors",
            Self::UnsafeEdit => "Could not verify a safe, stable formatting result",
        })
    }
}

impl std::error::Error for FormatError {}

/// Return the complete formatted text, preserving the original line endings
/// of retained lines. Warnings are allowed and remain visible to
/// [`stata_lint::lint_with_style`] at their new byte offsets.
///
/// # Errors
///
/// Returns [`FormatError::Syntax`] on syntax errors and [`FormatError::UnsafeEdit`]
/// if the changes cannot be verified. The borrowed input is always unchanged.
///
/// ```
/// let source = "  gen  x=y+1\r\n";
/// let formatted = stata_fmt::format(source).unwrap();
/// assert_eq!(formatted, "gen x = y + 1\r\n");
/// assert_eq!(stata_fmt::format(&formatted).unwrap(), formatted);
/// ```
pub fn format(source: &str) -> Result<String, FormatError> {
    format_with_indent_width(source, IndentWidth::default())
}

/// Like [`format`], using the given width for blocks and continuations.
pub fn format_with_indent_width(source: &str, width: IndentWidth) -> Result<String, FormatError> {
    format_with_options(source, &LintOptions::new(width))
}

/// Like [`format`], skipping edits from ignored rules. All syntax errors
/// prevent formatting, including errors hidden from the returned diagnostics.
pub fn format_with_options(source: &str, options: &LintOptions) -> Result<String, FormatError> {
    let (normalized, findings) = normalize(source, options)?;
    // ST024 now points into the normalized text, including any indentation edits.
    let Some((wrapped, markers)) = wrap::apply(&normalized, &findings, options) else {
        return Ok(normalized);
    };
    verify(&normalized, &findings, &wrapped, &markers, options)?;
    Ok(wrapped)
}

/// Apply the configured whitespace fixes without adding continuation lines.
pub fn fix_with_options(source: &str, options: &LintOptions) -> Result<String, FormatError> {
    normalize(source, options).map(|(text, _)| text)
}

fn normalize(source: &str, options: &LintOptions) -> Result<(String, Vec<Finding>), FormatError> {
    let mut findings = lint_for_formatting(source, options);
    if findings
        .iter()
        .any(|f| f.diagnostic.severity == Severity::Error)
    {
        let diagnostics = findings
            .into_iter()
            .map(|finding| finding.diagnostic)
            .filter(|d| d.severity != Severity::Style && !options.is_ignored(d.code))
            .collect();
        return Err(FormatError::Syntax(diagnostics));
    }

    let normalized = apply(source, &findings)?;
    if normalized != source {
        findings = verify(source, &findings, &normalized, &[], options)?;
    }

    Ok((normalized, findings))
}

fn verify(
    source: &str,
    findings: &[Finding],
    formatted: &str,
    markers: &[usize],
    options: &LintOptions,
) -> Result<Vec<Finding>, FormatError> {
    let checked = lint_for_formatting(formatted, options);
    if checked.iter().any(|f| f.edit.is_some())
        || !diagnostics(findings).eq(diagnostics(&checked))
        || !contents(source, &[]).eq(contents(formatted, markers))
    {
        return Err(FormatError::UnsafeEdit);
    }
    Ok(checked)
}

// Offsets may move, but the ordered diagnostics must otherwise be identical.
fn diagnostics(findings: &[Finding]) -> impl Iterator<Item = (Severity, &str, &str)> {
    findings
        .iter()
        .map(|f| &f.diagnostic)
        .filter(|d| d.severity != Severity::Style)
        .map(|d| (d.severity, d.code, d.message.as_ref()))
}

// Compare command boundaries and every original token, including comments.
// Only the exact continuation markers just inserted may be skipped.
fn contents<'a>(
    source: &'a str,
    markers: &[usize],
) -> impl Iterator<Item = (bool, TokenKind, &'a str)> {
    let tokens = lex(source);
    let mut starts = commands_from_tokens(&tokens)
        .into_iter()
        .map(|command| command.span.start)
        .peekable();
    let mut inserted = markers.iter().copied().peekable();
    tokens
        .into_iter()
        .filter(|t| !matches!(t.kind, TokenKind::Whitespace | TokenKind::Newline))
        .filter_map(move |t| {
            let text = &source[t.span.start..t.span.end];
            if t.kind == TokenKind::ContinuationComment
                && text == "///"
                && inserted.next_if_eq(&t.span.start).is_some()
            {
                return None;
            }
            Some((starts.next_if_eq(&t.span.start).is_some(), t.kind, text))
        })
}

// All spans refer to the original UTF-8 input. Copy each unchanged interval
// once and reject overlaps, invalid boundaries and non-whitespace edits.
fn apply(source: &str, findings: &[Finding]) -> Result<String, FormatError> {
    let mut output = String::with_capacity(source.len());
    let mut cursor = 0;
    let mut previous_start = None;
    for finding in findings {
        let Some(edit) = &finding.edit else { continue };
        let start = edit.span.start;
        let end = edit.span.end;
        let original = source.get(start..end).ok_or(FormatError::UnsafeEdit)?;
        let safe = match finding.diagnostic.code {
            "ST013" | "ST014" | "ST015" | "ST016" | "ST017" | "ST018" => {
                original.bytes().all(|b| matches!(b, b' ' | b'\t'))
                    && edit.replacement.bytes().all(|b| b == b' ')
            }
            "ST019" => {
                edit.replacement.is_empty()
                    && original
                        .bytes()
                        .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
            }
            _ => false,
        };
        if !safe || finding.diagnostic.severity != Severity::Style || previous_start == Some(start)
        {
            return Err(FormatError::UnsafeEdit);
        }
        output.push_str(source.get(cursor..start).ok_or(FormatError::UnsafeEdit)?);
        output.push_str(&edit.replacement);
        cursor = end;
        previous_start = Some(start);
    }
    output.push_str(&source[cursor..]);
    Ok(output)
}
