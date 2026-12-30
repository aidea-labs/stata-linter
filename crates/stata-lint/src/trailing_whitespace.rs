use stata_syntax::{
    Command, Span, Token,
    TokenKind::{Newline, Whitespace},
};

use crate::{Diagnostic, Finding, Severity, TextEdit};

// Work only between logical commands. Opaque tokens (including comments and
// input data) break a run, and newlines inside a command never enter it.
fn excess_blank_lines(
    source: &str,
    tokens: &[Token],
    commands: &[Command],
) -> impl Iterator<Item = Span> {
    let runs = commands.windows(2).flat_map(move |pair| {
        let gap = &tokens[pair[0].token_range.end..pair[1].token_range.start];
        gap.split(move |token| match token.kind {
            Newline => false,
            Whitespace => !source[token.span.start..token.span.end]
                .bytes()
                .all(|b| matches!(b, b' ' | b'\t')),
            _ => true,
        })
    });
    runs.filter_map(|run| {
        // The first newline ends the preceding line. Keep the next one too,
        // even if it terminates an otherwise dangling continuation.
        let mut breaks = run.iter().filter(|t| t.kind == Newline);
        Some(Span {
            start: breaks.nth(1)?.span.end,
            end: breaks.next_back()?.span.end,
        })
    })
}

fn remove(span: Span, code: &'static str, message: &'static str, findings: &mut Vec<Finding>) {
    findings.push(Finding {
        diagnostic: Diagnostic {
            severity: Severity::Style,
            code,
            message: message.into(),
            offset: span.start,
        },
        edit: Some(TextEdit {
            span,
            replacement: String::new(),
        }),
    });
}

pub(super) fn check(
    source: &str,
    tokens: &[Token],
    commands: &[Command],
    findings: &mut Vec<Finding>,
) {
    let mut excess = excess_blank_lines(source, tokens, commands).peekable();
    let mut skip_until = 0;
    for (index, token) in tokens.iter().enumerate() {
        // ST019 owns entire extra lines, including any trailing whitespace.
        if token.span.start < skip_until {
            continue;
        }
        if let Some(span) = excess.next_if(|span| span.start == token.span.start) {
            remove(
                span,
                "ST019",
                "Keep at most one blank line between commands",
                findings,
            );
            skip_until = span.end;
            continue;
        }
        if token.kind != Whitespace || tokens.get(index + 1).is_some_and(|t| t.kind != Newline) {
            continue;
        }
        let Span { start, end } = token.span;
        let start = start + source[start..end].trim_end_matches([' ', '\t']).len();
        // Removing the gap between CR and LF would join two line endings.
        if start == end || (source[..start].ends_with('\r') && source[end..].starts_with('\n')) {
            continue;
        }
        remove(
            Span { start, end },
            "ST018",
            "Remove trailing whitespace",
            findings,
        );
    }
}
