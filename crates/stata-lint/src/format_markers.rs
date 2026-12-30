use stata_syntax::{Span, Token, TokenKind};

use crate::{Diagnostic, Finding, Severity};

fn unmatched(offset: usize, message: &'static str) -> Diagnostic {
    Diagnostic {
        severity: Severity::Warning,
        code: "ST023",
        message,
        offset,
    }
}

// Keep the whole file in the parser so blocks and analysis still span locked lines.
pub(super) fn check(
    source: &str,
    tokens: &[Token],
    styles: &mut Vec<Finding>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut open = Vec::new();
    let mut locked = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        if token.kind != TokenKind::SlashComment {
            continue;
        }
        let Span { start, end } = token.span;
        let marker = source[start..end].trim_end_matches([' ', '\t']);
        if !matches!(marker, "// fmt: off" | "// fmt: on") {
            continue;
        }
        let before = source[..start].trim_end_matches([' ', '\t']);
        if !before.is_empty() && !before.ends_with(['\r', '\n']) {
            continue;
        }
        if marker == "// fmt: off" {
            open.push((before.len(), start));
            continue;
        }

        // Store only outermost ranges, including indentation and the final newline.
        let first = match open.pop() {
            Some((first, _)) if open.is_empty() => first,
            Some(_) => continue,
            None => {
                diagnostics.push(unmatched(
                    start,
                    "Missing '// fmt: off' before '// fmt: on'",
                ));
                before.len()
            }
        };
        let after = tokens
            .get(index + 1)
            .map_or(end, |newline| newline.span.end);
        locked.push(first..after);
    }
    if let Some(&(first, _)) = open.first() {
        locked.push(first..source.len());
    }
    for (_, offset) in open {
        diagnostics.push(unmatched(
            offset,
            "Missing '// fmt: on' after '// fmt: off'",
        ));
    }
    if locked.is_empty() {
        return;
    }
    styles.retain(|finding| {
        // Include style findings without edits as well as whitespace replacements.
        let offset = finding.diagnostic.offset;
        let index = locked.partition_point(|range| range.end <= offset);
        !locked.get(index).is_some_and(|range| {
            range.contains(&offset)
                || finding
                    .edit
                    .as_ref()
                    .is_some_and(|edit| edit.span.end > range.start)
        })
    });
}
