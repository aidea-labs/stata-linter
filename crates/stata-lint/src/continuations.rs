use stata_syntax::{Command, Delimiter, Token, TokenKind::*};

use crate::{Diagnostic, Severity};

pub(super) fn check(tokens: &[Token], commands: &[Command], diagnostics: &mut Vec<Diagnostic>) {
    let mut mode = Delimiter::Newline;
    for (index, command) in commands.iter().enumerate() {
        let first = tokens[command.token_range.start].kind;
        let end = command.token_range.end;
        let last = tokens[end - 1].kind;
        if let Delimit(delimiter) = first {
            mode = delimiter;
        }
        // A marker after a command terminator belongs to a separate comment.
        if last == Semicolon && (mode == Delimiter::Semicolon || matches!(first, Delimit(_))) {
            continue;
        }
        // In semicolon mode even a later line's unclosed comment can hide the terminator.
        if mode == Delimiter::Semicolon
            && index + 1 == commands.len()
            && tokens
                .last()
                .is_some_and(|t| t.kind == UnterminatedBlockComment)
        {
            continue;
        }

        // Successful continuations are already inside the command's token range.
        // Only a continuation marker can carry its trailing trivia past a newline.
        let mut tail = tokens[end..].iter().peekable();
        let mut marker = None;
        while let Some(token) = tail.next() {
            match token.kind {
                Whitespace | BlockComment => {}
                ContinuationComment => {
                    marker = Some(token.span.start);
                    tail.next_if(|next| next.kind == Newline);
                }
                // ST002 already explains why the rest of the command is missing.
                UnterminatedBlockComment => {
                    marker = None;
                    break;
                }
                _ => break,
            }
        }
        if let Some(offset) = marker {
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                code: "ST011",
                message: "Missing continuation after '///'",
                offset,
            });
        } else if mode == Delimiter::Semicolon
            && !matches!(first, Delimit(_))
            && !matches!(
                last,
                MataBlock
                    | PythonBlock
                    | UnterminatedMataBlock
                    | UnterminatedPythonBlock
                    | UnterminatedString
                    | UnterminatedLocalMacro
                    | UnterminatedGlobalMacro
            )
        {
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                code: "ST012",
                message: "Missing ';' at end of command",
                offset: command.span.end,
            });
        }
    }
}
