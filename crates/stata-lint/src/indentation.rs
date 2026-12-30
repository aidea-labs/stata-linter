use std::{ops::Range, string::String, sync::OnceLock};

use stata_syntax::{
    BraceBlocks, Command, Delimiter, ProgramBlocks, Span, Token, TokenKind::*,
    lexer::star_comment_continues,
};

use crate::{Diagnostic, Finding, LintOptions, Severity, TextEdit, WrapMode};

const MAX_WIDTH: usize = 16;

struct Messages {
    command: String,
    comment: String,
    continuation: String,
}

/// Spaces per block level and per continuation. Defaults to four.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndentWidth(usize);

impl Default for IndentWidth {
    fn default() -> Self {
        Self(4)
    }
}

impl IndentWidth {
    /// Returns `None` for widths outside 1..=16.
    pub fn new(spaces: usize) -> Option<Self> {
        (1..=MAX_WIDTH).contains(&spaces).then_some(Self(spaces))
    }

    pub fn get(self) -> usize {
        self.0
    }

    /// Advance a zero-based column within a line. Tabs reach the next indent stop.
    pub fn advance_column(self, column: usize, ch: char) -> usize {
        column
            + if ch == '\t' {
                self.0 - column % self.0
            } else {
                1
            }
    }

    // Store each message at most once, even for deeply nested blocks.
    fn messages(self) -> &'static Messages {
        static MESSAGES: [OnceLock<Messages>; MAX_WIDTH] = [const { OnceLock::new() }; MAX_WIDTH];
        let n = self.get();
        MESSAGES[n - 1].get_or_init(|| {
            let unit = if n == 1 { "space" } else { "spaces" };
            Messages {
                command: format!("Incorrect command indentation (use {n} {unit} per block level)"),
                comment: format!("Incorrect comment indentation (use {n} {unit} per block level)"),
                continuation: continuation_message(n),
            }
        })
    }
}

fn continuation_message(spaces: usize) -> String {
    let unit = if spaces == 1 { "space" } else { "spaces" };
    format!("Incorrect continuation indentation (use {spaces} {unit} beyond the command)")
}

enum Line {
    Command,
    Comment,
    Continuation(usize),
    Terminator,
}

fn check_indent(
    source: &str,
    span: Span,
    base: usize,
    width: IndentWidth,
    line: Line,
    findings: &mut Vec<Finding>,
) {
    let expected = match line {
        Line::Command | Line::Comment | Line::Terminator => base,
        Line::Continuation(levels) => base + levels * width.get(),
    };
    let actual = &source[span.start..span.end];
    if (actual.len() == expected && actual.bytes().all(|b| b == b' '))
        || !actual.bytes().all(|b| matches!(b, b' ' | b'\t'))
    {
        return;
    }
    let (code, message) = match line {
        Line::Command => ("ST013", width.messages().command.as_str().into()),
        Line::Comment => ("ST013", width.messages().comment.as_str().into()),
        Line::Continuation(1) => ("ST014", width.messages().continuation.as_str().into()),
        Line::Continuation(_) => ("ST014", continuation_message(expected - base).into()),
        Line::Terminator => ("ST014", "Align the standalone ';' with the command".into()),
    };
    findings.push(Finding {
        diagnostic: Diagnostic {
            severity: Severity::Style,
            code,
            message,
            offset: span.start,
        },
        edit: Some(TextEdit {
            span,
            replacement: " ".repeat(expected),
        }),
    });
}

// Only a run of spaces and tabs at the very start of a physical line is
// replaceable. This also excludes later commands on a semicolon-delimited line.
fn leading_indent(tokens: &[Token], index: usize) -> Option<Span> {
    let end = tokens[index].span.start;
    let before = &tokens[..index];
    let (start, before) = match before.split_last() {
        Some((token, rest)) if token.kind == Whitespace => (token.span.start, rest),
        _ => (end, before),
    };
    if let Some((newline, previous)) = before.split_last()
        && (newline.kind != Newline
            || previous
                .last()
                .is_some_and(|t| t.kind == ContinuationComment))
    {
        return None;
    }
    Some(Span { start, end })
}

// Only inspect gaps between logical commands. This excludes comments inside
// continuations and semicolon-delimited arguments, including raw macro text.
fn check_comments(
    source: &str,
    tokens: &[Token],
    gap: Range<usize>,
    base: usize,
    width: IndentWidth,
    findings: &mut Vec<Finding>,
) {
    for index in gap {
        let token = tokens[index];
        let mut tail = &tokens[index + 1..];
        match token.kind {
            StarComment => {
                // A continued star comment is tokenized one physical line at a
                // time. Its last line can itself start with a literal star.
                let text = &source[token.span.start..token.span.end];
                if text.contains(['\r', '\n'])
                    || star_comment_continues(text)
                    || matches!(&tokens[..index], [.., prev, newline]
                        if newline.kind == Newline && prev.kind == StarComment
                            && star_comment_continues(&source[prev.span.start..prev.span.end]))
                {
                    continue;
                }
                // In semicolon mode the separator is outside the star token.
                if let [separator, rest @ ..] = tail
                    && separator.kind == Semicolon
                {
                    tail = rest;
                }
            }
            SlashComment | BlockComment => {}
            _ => continue,
        }
        // A block comment can close on a later line in front of more code.
        if tail
            .iter()
            .find(|t| t.kind != Whitespace)
            .is_some_and(|t| t.kind != Newline)
        {
            continue;
        }
        if let Some(span) = leading_indent(tokens, index) {
            check_indent(source, span, base, width, Line::Comment, findings);
        }
    }
}

fn has_literal_start(source: &str, tokens: &[Token], command: &Command, opens: bool) -> bool {
    let code = &tokens[command.token_range.clone()];
    // An embedded invocation can have Stata prefixes before the opaque token.
    if code.iter().any(|t| t.kind.is_mata() || t.kind.is_python()) {
        return false;
    }
    match code[0].kind {
        RightBrace | Delimit(_) => true,
        Word if command.head(source, tokens).is_some() => true,
        // A prefix block such as "quietly {" has no ordinary command head.
        Word | LeftBrace if opens => code.iter().all(|t| {
            matches!(
                t.kind,
                Word | Colon
                    | LeftBrace
                    | Semicolon
                    | Whitespace
                    | BlockComment
                    | Newline
                    | ContinuationComment
            )
        }),
        _ => false,
    }
}

// A terminating semicolon can share its line with a comment, but not more code.
fn standalone_terminator(source: &str, tail: &[Token]) -> bool {
    for token in tail {
        match token.kind {
            Whitespace => {}
            // InputData starts directly after the header's semicolon and
            // includes the newline before the first observation.
            InputData => {
                return source[token.span.start..token.span.end]
                    .trim_start_matches([' ', '\t'])
                    .starts_with(['\r', '\n']);
            }
            BlockComment if !source[token.span.start..token.span.end].contains(['\r', '\n']) => {}
            Newline | BlockComment | SlashComment | ContinuationComment => return true,
            _ => return false,
        }
    }
    true
}

fn is_plot(name: &str) -> bool {
    matches!(name, "histogram" | "lfit" | "line" | "marginsplot" | "plot")
        || (name.len() >= 2
            && ["graph", "scatter", "twoway"]
                .iter()
                .any(|full| full.starts_with(name)))
}

// A leading ')' aligns with its opener. Consume the entire line for the next
// continuation, even when a leading comment protects this line's indentation.
fn plot_levels(line: &[Token], depth: &mut usize) -> usize {
    let closes = line
        .iter()
        .filter(|t| t.kind != Whitespace)
        .take_while(|t| t.kind == RightParen)
        .count();
    let levels = 1 + depth.saturating_sub(closes);
    for token in line {
        match token.kind {
            LeftParen => *depth += 1,
            RightParen => *depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    levels
}

fn check_continuations(
    source: &str,
    tokens: &[Token],
    command: &Command,
    mode: Delimiter,
    base: usize,
    options: &LintOptions,
    findings: &mut Vec<Finding>,
) {
    let code = &tokens[command.token_range.clone()];
    // A missing ';' can absorb unrelated commands into the last command.
    if matches!(code[0].kind, Delimit(_))
        || (mode == Delimiter::Semicolon && code.last().unwrap().kind != Semicolon)
        || !code.iter().any(|t| t.kind == Newline)
    {
        return;
    }
    let literal = command.macro_text(source, tokens);
    let plot = options.wrap == WrapMode::Structural
        && command
            .head(source, tokens)
            .is_some_and(|head| is_plot(&source[head.name.start..head.name.end]));
    let mut depth = 0;
    // Only explicit newline tokens inside a logical command introduce a
    // continuation. Newlines in strings and block comments remain opaque.
    for (index, line) in code.split(|t| t.kind == Newline).enumerate() {
        let levels = if plot {
            plot_levels(line, &mut depth)
        } else {
            1
        };
        if index == 0 {
            continue;
        }
        let Some(first) = line.iter().find(|t| t.kind != Whitespace) else {
            continue;
        };
        if literal.is_some_and(|text| (text.start..text.end).contains(&first.span.start)) {
            continue;
        }
        let kind = match first.kind {
            StarComment
            | SlashComment
            | ContinuationComment
            | BlockComment
            | UnterminatedBlockComment
            | UnterminatedString
            | UnterminatedLocalMacro
            | UnterminatedGlobalMacro
            | Other => continue,
            Semicolon => {
                if mode != Delimiter::Semicolon
                    || !standalone_terminator(source, &tokens[command.token_range.end..])
                {
                    continue;
                }
                Line::Terminator
            }
            _ => Line::Continuation(levels),
        };
        let span = Span {
            start: line[0].span.start,
            end: first.span.start,
        };
        check_indent(source, span, base, options.indent_width, kind, findings);
    }
}

pub(super) fn check(
    source: &str,
    tokens: &[Token],
    commands: &[Command],
    braces: &BraceBlocks,
    programs: &ProgramBlocks,
    options: &LintOptions,
    findings: &mut Vec<Finding>,
) {
    // An unclosed block leaves the intended depth of the remaining file unknown.
    let unclosed = braces
        .blocks
        .iter()
        .filter(|b| b.close.is_none())
        .map(|b| b.command_range.start)
        .chain(
            programs
                .blocks
                .iter()
                .filter(|b| b.close.is_none())
                .map(|b| b.command_range.start),
        )
        .min()
        .unwrap_or(commands.len());
    let mut openings = braces.blocks.iter().peekable();
    let mut definitions = programs.blocks.iter().peekable();
    let mut unmatched = braces.unmatched_closing.iter().peekable();
    let mut mode = Delimiter::Newline;
    let width = options.indent_width;
    let comments = braces.unmatched_closing.is_empty() && !options.is_ignored("ST013");
    let gap_end = |next: usize| {
        commands
            .get(next)
            .map_or(tokens.len(), |c| c.token_range.start)
    };
    if comments {
        check_comments(source, tokens, 0..gap_end(0), 0, width, findings);
    }
    for (index, command) in commands[..unclosed].iter().enumerate() {
        if let Delimit(delimiter) = tokens[command.token_range.start].kind {
            mode = delimiter;
        }
        let opens = openings
            .next_if(|b| b.command_range.start == index)
            .is_some();
        if unmatched
            .next_if(|b| b.start == command.span.start)
            .is_some()
        {
            continue;
        }
        let base = programs.command_depths[index] * width.get();
        if comments {
            // A closer's depth already excludes its block. An opener (also
            // "} else {") adds one level for the gap before the next command.
            let defines = definitions
                .next_if(|b| b.command_range.start == index)
                .is_some();
            let after = base + usize::from(opens || defines) * width.get();
            let end = command.token_range.end;
            if mode == Delimiter::Newline
                || matches!(tokens[end - 1].kind, Semicolon | MataBlock | PythonBlock)
            {
                check_comments(
                    source,
                    tokens,
                    end..gap_end(index + 1),
                    after,
                    width,
                    findings,
                );
            }
        }
        if !has_literal_start(source, tokens, command, opens) {
            continue;
        }
        // A command after ';' has no leading indent of its own, but its
        // continuation lines still have a known block depth.
        if let Some(span) = leading_indent(tokens, command.token_range.start) {
            check_indent(source, span, base, width, Line::Command, findings);
        }
        check_continuations(source, tokens, command, mode, base, options, findings);
    }
}
