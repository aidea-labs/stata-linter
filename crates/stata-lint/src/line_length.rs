use stata_syntax::{Span, Token, TokenKind};

use crate::{Diagnostic, Finding, LintOptions, Severity, TextEdit};

// Stream the enabled whitespace replacements without allocating a second file.
// Map added spaces to their insertion point in the original UTF-8 source.
fn normalized<'a>(
    source: &'a str,
    mut edits: Vec<&'a TextEdit>,
) -> impl Iterator<Item = (usize, char)> {
    edits.sort_unstable_by_key(|edit| edit.span.start);
    let end = source.len();
    let mut cursor = 0;
    edits
        .into_iter()
        .map(|edit| (edit.span, edit.replacement.as_str()))
        .chain([(Span { start: end, end }, "")])
        .flat_map(move |(span, replacement)| {
            let start = cursor;
            cursor = span.end;
            let unchanged = source[start..span.start]
                .char_indices()
                .map(move |(index, ch)| (start + index, ch));
            // All edited spans contain only ASCII whitespace.
            let spaces = replacement
                .char_indices()
                .map(move |(index, ch)| ((span.start + index).min(span.end), ch));
            unchanged.chain(spaces)
        })
}

pub(super) fn check(
    source: &str,
    tokens: &[Token],
    options: &LintOptions,
    styles: &[Finding],
) -> Vec<Finding> {
    let edits = styles
        .iter()
        .filter(|finding| !options.is_ignored(finding.diagnostic.code))
        .filter_map(|finding| finding.edit.as_ref())
        .collect();
    let mut opaque = tokens
        .iter()
        .filter(|t| t.kind.is_mata() || t.kind.is_python() || t.kind == TokenKind::InputData)
        .peekable();
    let limit = options.line_length.get();
    let mut findings = Vec::new();
    let mut start = 0;
    let mut width = 0;
    let mut overflow = None;
    // Either half of CRLF resets the width. The extra reset cannot emit a finding.
    for (index, ch) in normalized(source, edits).chain([(source.len(), '\n')]) {
        if !matches!(ch, '\r' | '\n') {
            width = options.indent_width.advance_column(width, ch);
            if width > limit {
                overflow.get_or_insert(index);
            }
            continue;
        }
        if let Some(offset) = overflow.take() {
            // Skip the whole physical line, even if a prefix precedes embedded code.
            while opaque.next_if(|token| token.span.end <= start).is_some() {}
            if opaque.peek().is_none_or(|token| token.span.start >= index) {
                findings.push(Finding {
                    diagnostic: Diagnostic {
                        severity: Severity::Style,
                        code: "ST024",
                        message: format!(
                            "Line too long ({width} columns, limit {limit}, {} over)",
                            width - limit
                        )
                        .into(),
                        offset,
                    },
                    edit: None,
                });
            }
        }
        start = index + 1;
        width = 0;
    }
    findings
}
