use std::{collections::HashSet, ops::RangeInclusive};

use stata_syntax::{
    Command, CommandHead, Delimiter, PrefixKind, ProgramBlocks, Token, TokenKind::*,
};

use crate::{Finding, inline_spacing};

pub(super) struct RawArguments {
    // Retain the actual prefix chain, stopping at the program that owns `0'.
    head: CommandHead,
    pub local_program: bool,
}

// Classify once per logical command so both advice and edits respect raw
// arguments. A locally defined program can shadow a standard abbreviation.
pub(super) fn raw_arguments(
    source: &str,
    tokens: &[Token],
    commands: &[Command],
    programs: &ProgramBlocks,
) -> Vec<Option<RawArguments>> {
    let defined: HashSet<_> = programs
        .blocks
        .iter()
        .map(|block| &source[block.name.start..block.name.end])
        .collect();
    commands
        .iter()
        .map(|command| {
            let head = command.head_with_programs(source, tokens, |word| defined.contains(word))?;
            let local_program = defined.contains(&source[head.name.start..head.name.end]);
            (local_program
                || inline_spacing::has_free_text(
                    source,
                    head.name,
                    &tokens[command.token_range.clone()],
                ))
            .then_some(RawArguments {
                head,
                local_program,
            })
        })
        .collect()
}

// Macro expansion can supply the option separator, option name, or even
// a filename. Do not guess the expanded header. This is deliberately
// conservative, including macro-like characters inside string literals.
fn dynamic_header(source: &str, span: stata_syntax::Span) -> bool {
    source[span.start..span.end].contains(['`', '$'])
}

pub(super) fn dynamic_simulate_end(source: &str, head: &CommandHead) -> Option<usize> {
    head.prefixes
        .iter()
        .filter(|p| p.kind == PrefixKind::Simulate && dynamic_header(source, p.span))
        .map(|p| p.span.end)
        .max()
}

// In simulate's saving() option the unquoted filename is literal text:
// changing whitespace can select a different file. Keep the entire argument
// verbatim, including suboptions, without disabling edits to the inner command.
fn simulation_files(
    source: &str,
    code: &[Token],
    head: &CommandHead,
    ranges: &mut Vec<RangeInclusive<usize>>,
) {
    for prefix in head
        .prefixes
        .iter()
        .filter(|p| p.kind == PrefixKind::Simulate)
    {
        if dynamic_header(source, prefix.span) {
            ranges.push(prefix.name.end..=prefix.span.end - 1);
            continue;
        }
        let mut depth = 0usize;
        let mut options = false;
        let mut saving = false;
        let mut start = None;
        for token in code
            .iter()
            .filter(|t| t.span.start >= prefix.name.end && t.span.end <= prefix.span.end)
        {
            match token.kind {
                Comma if depth == 0 => {
                    options = true;
                    saving = false;
                }
                Word if depth == 0 => {
                    let word = &source[token.span.start..token.span.end];
                    saving = options && word.len() >= 2 && "saving".starts_with(word);
                }
                LeftParen | LeftBracket | LeftBrace => {
                    if depth == 0 && saving && token.kind == LeftParen {
                        start = Some(token.span.end);
                    }
                    depth += 1;
                    saving = false;
                }
                RightParen | RightBracket | RightBrace => {
                    depth = depth.saturating_sub(1);
                    if depth == 0
                        && let Some(start) = start.take()
                    {
                        ranges.push(start..=token.span.start);
                    }
                    saving = false;
                }
                Whitespace | BlockComment | Newline | ContinuationComment => {}
                _ => saving = false,
            }
        }
    }
}

// Whitespace in unquoted text can be data, even across lines. Share the same
// exclusions across indentation, comma, operator and whitespace rules.
pub(super) fn retain_safe_edits(
    source: &str,
    tokens: &[Token],
    commands: &[Command],
    raw_arguments: &[Option<RawArguments>],
    findings: &mut Vec<Finding>,
) {
    if findings.is_empty() {
        return;
    }
    let mut ranges = Vec::new();
    let mut mode = Delimiter::Newline;
    for (command, raw) in commands.iter().zip(raw_arguments) {
        let code = &tokens[command.token_range.clone()];
        if let Delimit(delimiter) = code[0].kind {
            mode = delimiter;
            continue;
        }
        // Trailing blanks may start after a non-ASCII space or block comment.
        // Stop before the newline or semicolon that terminates the command.
        let last = code.last().unwrap();
        let end = if mode == Delimiter::Semicolon && last.kind == Semicolon {
            last.span.start
        } else {
            tokens[command.token_range.end..]
                .iter()
                .take_while(|t| matches!(t.kind, Whitespace | BlockComment))
                .last()
                .map_or(last.span.end, |t| t.span.end)
        };
        // Protect only genuine outer simulation filenames before the raw tail.
        // The tail itself need not form a valid prefix or inner command.
        if let Some(raw) = raw {
            simulation_files(source, code, &raw.head, &mut ranges);
            ranges.push(raw.head.name.end..=end);
            continue;
        }
        let Some(head) = command.head(source, tokens) else {
            // A computed command name can introduce a macro definition.
            if code
                .iter()
                .any(|t| matches!(t.kind, LocalMacro | GlobalMacro | Other))
            {
                ranges.push(command.span.start..=end);
            }
            continue;
        };
        simulation_files(source, code, &head, &mut ranges);
        let literal = command.macro_text(source, tokens);
        let dynamic_end = dynamic_simulate_end(source, &head);
        let mut text_option = false;
        let mut depth = 0usize;
        let mut start = None;
        for token in code {
            if dynamic_end.is_some_and(|end| token.span.start < end) {
                continue;
            }
            // A colon outside a parsed prefix can introduce another command,
            // as in "version 18: local msg a,b".
            if literal.is_some_and(|span| token.span.start >= span.start)
                || (token.kind == Colon && token.span.start >= head.name.end)
                || matches!(token.kind, UnterminatedLocalMacro | UnterminatedGlobalMacro)
                || (token.kind == Other && source[token.span.start..].starts_with('`'))
                || (token.kind == Operator && source[token.span.start..].starts_with("//"))
            {
                start.get_or_insert(token.span.start);
                break;
            }
            // Graph titles and annotations can contain unquoted text.
            // Resume formatting only after the matching closing parenthesis.
            match token.kind {
                Word => {
                    let word = &source[token.span.start..token.span.end];
                    text_option =
                        word.ends_with("title") || matches!(word, "note" | "caption" | "text");
                }
                LeftParen if text_option || depth > 0 => {
                    start.get_or_insert(token.span.end);
                    depth += 1;
                    text_option = false;
                }
                RightParen if depth > 0 => {
                    depth -= 1;
                    if depth == 0 {
                        ranges.push(start.take().unwrap()..=token.span.start);
                    }
                    text_option = false;
                }
                Whitespace | BlockComment | Newline | ContinuationComment => {}
                _ => text_option = false,
            }
        }
        if let Some(start) = start {
            ranges.push(start..=end);
        }
    }
    // Prefix-specific ranges can overlap other raw-text exclusions.
    ranges.sort_unstable_by_key(|r| *r.start());
    let mut merged: Vec<RangeInclusive<usize>> = Vec::new();
    for range in ranges {
        if let Some(last) = merged.last_mut()
            && range.start() <= last.end()
        {
            *last = *last.start()..=(*last.end()).max(*range.end());
        } else {
            merged.push(range);
        }
    }
    findings.retain(|f| {
        let offset = f.diagnostic.offset;
        let index = merged.partition_point(|r| *r.end() < offset);
        !merged.get(index).is_some_and(|r| r.contains(&offset))
    });
}
