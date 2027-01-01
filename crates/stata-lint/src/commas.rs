use stata_syntax::{Command, Delimiter, Span, Token, TokenKind::*};

use crate::{Diagnostic, Finding, Severity, TextEdit};

fn check_gap(source: &str, left: &Token, right: &Token, findings: &mut Vec<Finding>) {
    let span = Span {
        start: left.span.end,
        end: right.span.start,
    };
    let actual = &source[span.start..span.end];
    let (expected, message) = if right.kind == Comma {
        ("", "Remove whitespace before ','")
    } else {
        (" ", "Use one space after ','")
    };
    if actual == expected || !actual.bytes().all(|b| matches!(b, b' ' | b'\t')) {
        return;
    }
    findings.push(Finding {
        diagnostic: Diagnostic {
            severity: Severity::Style,
            code: "ST015",
            message: message.into(),
            offset: span.start,
        },
        edit: Some(TextEdit {
            span,
            replacement: expected.to_owned(),
        }),
    });
}

// The width in %9,2f can also be a macro. Calendar formats can contain
// punctuation immediately after the date mask, as in %tdMonth_DD,_CCYY.
fn in_format(source: &str, left: &Token) -> bool {
    let prefix = &source[..left.span.start];
    let flags = match left.kind {
        Number | LocalMacro | GlobalMacro => prefix,
        Word if source[left.span.start..left.span.end].starts_with(['t', 'd']) => {
            prefix.trim_end_matches(|c: char| c.is_ascii_digit())
        }
        _ => return false,
    };
    flags.trim_end_matches(['-', '+', '~']).ends_with('%')
}

fn check_command(source: &str, code: &[Token], findings: &mut Vec<Finding>) {
    // Keep physical line boundaries and comments in the stream. An adjacent
    // gap is then always separate from indentation and the contents of tokens.
    let mut visible = code.iter().filter(|t| t.kind != Whitespace).peekable();
    let mut previous = None;
    while let Some(token) = visible.next() {
        let left = previous.replace(token);
        if token.kind != Comma {
            continue;
        }
        let Some(left) = left else { continue };
        let right = visible.peek().copied();
        if left.kind == Comma || right.is_some_and(|t| t.kind == Comma) || in_format(source, left) {
            continue;
        }
        if matches!(
            left.kind,
            Word | Number
                | MissingValue
                | String
                | LocalMacro
                | GlobalMacro
                | RightParen
                | RightBracket
                | LeftParen
                | LeftBracket
                | Operator
                | Colon
        ) {
            check_gap(source, left, token, findings);
        }
        if let Some(right) = right
            && matches!(
                right.kind,
                Word | Number
                    | MissingValue
                    | String
                    | LocalMacro
                    | GlobalMacro
                    | LeftParen
                    | LeftBracket
                    | Operator
                    | ContinuationComment
            )
        {
            check_gap(source, token, right, findings);
        }
    }
}

pub(super) fn check(
    source: &str,
    tokens: &[Token],
    commands: &[Command],
    findings: &mut Vec<Finding>,
) {
    let mut mode = Delimiter::Newline;
    for command in commands {
        let code = &tokens[command.token_range.clone()];
        if let Delimit(delimiter) = code[0].kind {
            mode = delimiter;
            continue;
        }
        let Some(head) = command.head(source, tokens) else {
            continue;
        };
        let name = &source[head.name.start..head.name.end];
        if !code.iter().any(|t| t.kind == Comma)
            || (mode == Delimiter::Semicolon && code.last().unwrap().kind != Semicolon)
            || (name.len() >= 4 && "foreach".starts_with(name))
            || matches!(name, "note" | "notes" | "char" | "shell" | "winexec")
        {
            continue;
        }

        // A bare // is only a Stata comment after whitespace. Adding a space
        // before it could change which lines belong to this command.
        let literal = command.macro_text(source, tokens);
        let start = crate::protected::dynamic_simulate_end(source, &head)
            .map_or(0, |end| code.partition_point(|t| t.span.start < end));
        let code = &code[start..];
        let end = code.iter().position(|t| {
            literal.is_some_and(|text| t.span.start >= text.start)
                || matches!(t.kind, UnterminatedLocalMacro | UnterminatedGlobalMacro)
                || (t.kind == Other && source[t.span.start..].starts_with('`'))
                || (t.kind == Operator && source[t.span.start..].starts_with("//"))
        });
        check_command(source, &code[..end.unwrap_or(code.len())], findings);
    }
}
