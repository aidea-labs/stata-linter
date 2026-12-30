use stata_syntax::{BraceBlocks, Command, Token, TokenKind::*};

use crate::{Diagnostic, Severity};

pub(super) fn check(
    source: &str,
    tokens: &[Token],
    commands: &[Command],
    braces: &BraceBlocks,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut report = |offset, code, message| {
        diagnostics.push(Diagnostic {
            severity: Severity::Error,
            code,
            message,
            offset,
        });
    };
    for block in &braces.blocks {
        if block.close.is_none() {
            report(block.open.start, "ST006", "Unclosed '{'");
        }
    }
    for close in &braces.unmatched_closing {
        report(close.start, "ST007", "Unmatched closing '}'");
    }

    let mut stack = Vec::new();
    for command in commands {
        let text = command.macro_text(source, tokens);
        let mut inline_depth = 0usize;
        let mut brackets = tokens[command.token_range.clone()]
            .iter()
            .filter(|t| {
                if text.is_none_or(|span| t.span.start < span.start) {
                    return true;
                }
                // Inline `=expr' and `:function' still run within unquoted text.
                if t.kind == Other {
                    let rest = &source[t.span.start..];
                    if rest.starts_with("`=") || rest.starts_with("`:") {
                        inline_depth += 1;
                    } else if rest.starts_with('\'') {
                        inline_depth = inline_depth.saturating_sub(1);
                    }
                }
                inline_depth > 0
            })
            .filter(|t| matches!(t.kind, LeftParen | RightParen | LeftBracket | RightBracket))
            .peekable();
        while let Some(token) = brackets.next() {
            let offset = token.span.start;
            let found = token.kind;
            if matches!(found, LeftParen | LeftBracket) {
                let expected = if found == LeftParen {
                    RightParen
                } else {
                    RightBracket
                };
                stack.push((expected, offset));
                continue;
            }

            let Some((expected, _)) = stack.pop() else {
                let message = if found == RightParen {
                    "Unmatched closing ')'"
                } else {
                    "Unmatched closing ']'"
                };
                report(offset, "ST004", message);
                continue;
            };
            if found == expected {
                continue;
            }

            let message = if expected == RightParen {
                "Mismatched closing ']', expected ')'"
            } else {
                "Mismatched closing ')', expected ']'"
            };
            report(offset, "ST005", message);

            // Recover at the outer pair in ([) and ([)], but preserve its
            // closer in ([)) where only the inner closing token is wrong.
            let outer = stack.last().map(|&(kind, _)| kind);
            let next = brackets.peek().map(|t| t.kind);
            if outer == Some(found) && next != Some(found) {
                stack.pop();
            }
            if next == Some(expected) && outer != Some(expected) {
                brackets.next();
            }
        }
        for (expected, offset) in stack.drain(..) {
            let message = if expected == RightParen {
                "Unclosed '('"
            } else {
                "Unclosed '['"
            };
            report(offset, "ST003", message);
        }
    }
}
