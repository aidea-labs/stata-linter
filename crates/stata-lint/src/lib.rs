mod brackets;
mod commas;
mod continuations;
mod format_markers;
mod indentation;
mod inline_spacing;
mod line_length;
mod local_scope;
mod macros;
mod missing_filter;
mod operator_spacing;
mod options;
mod protected;
mod random_seed;
mod trailing_whitespace;

use std::{borrow::Cow, fmt};

pub use indentation::IndentWidth;
pub use options::{LineLength, LintOptions, UnknownRule, WrapMode};
use stata_syntax::{
    Command, Span, Token, TokenKind, abbreviations, brace_blocks_from_commands,
    commands_from_tokens, lexer::lex_with_delimiter_recovery, program_blocks_from_commands,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Style,
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Style => "style",
        })
    }
}

/// Syntax checks use static messages. Style checks may include measured values.
#[derive(Debug)]
pub struct Diagnostic<M = &'static str> {
    pub severity: Severity,
    pub code: &'static str,
    pub message: M,
    pub offset: usize,
}

/// A suggested replacement in the original, unmodified UTF-8 source.
///
/// In 0.2, this type uses the matching stata-syntax 0.2 Span type.
/// Callers naming the Span type directly must upgrade that dependency too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    /// Half-open byte range. An empty span indicates an insertion.
    pub span: Span,
    pub replacement: String,
}

#[derive(Debug)]
pub struct Finding {
    pub diagnostic: Diagnostic<Cow<'static, str>>,
    pub edit: Option<TextEdit>,
}

fn is_display_warning(source: &str, name: Span, token: &Token) -> bool {
    let name = &source[name.start..name.end];
    token.kind == TokenKind::UnterminatedString
        && source[token.span.start..].starts_with('"')
        && abbreviations::command(name) == "display"
}

fn string_severity(source: &str, tokens: &[Token], commands: &[Command], index: usize) -> Severity {
    let pos = commands.partition_point(|command| command.token_range.end <= index);
    if commands
        .get(pos)
        .filter(|command| command.token_range.contains(&index))
        .and_then(|command| command.head(source, tokens))
        .is_some_and(|head| is_display_warning(source, head.name, &tokens[index]))
    {
        Severity::Warning
    } else {
        Severity::Error
    }
}

/// Check syntax only, without reporting style issues.
pub fn lint(source: &str) -> Vec<Diagnostic> {
    let mut diagnostics = check(source, None);
    diagnostics.sort_unstable_by_key(|issue| issue.offset);
    diagnostics
}

/// Check syntax, analysis warnings and style in source order, without applying edits.
pub fn lint_with_style(source: &str) -> Vec<Finding> {
    lint_with_options(source, &LintOptions::default())
}

/// Like [`lint_with_style`], using the given width for blocks and continuations.
pub fn lint_with_indent_width(source: &str, width: IndentWidth) -> Vec<Finding> {
    lint_with_options(source, &LintOptions::new(width))
}

/// Check all rules, omitting ignored findings and their suggested edits.
/// An ignored syntax error can still prevent a formatter from rewriting the file.
pub fn lint_with_options(source: &str, options: &LintOptions) -> Vec<Finding> {
    collect_findings(source, options, false)
}

/// Include hidden errors and warnings for before/after checks while applying
/// only enabled style rules, including the project's line width and exclusions.
pub fn lint_for_formatting(source: &str, options: &LintOptions) -> Vec<Finding> {
    collect_findings(source, options, true)
}

fn collect_findings(
    source: &str,
    options: &LintOptions,
    include_hidden_diagnostics: bool,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    let diagnostics = check(source, Some((options, &mut findings)));
    findings.extend(diagnostics.into_iter().map(|diagnostic| Finding {
        diagnostic: Diagnostic {
            severity: diagnostic.severity,
            code: diagnostic.code,
            message: diagnostic.message.into(),
            offset: diagnostic.offset,
        },
        edit: None,
    }));
    findings.retain(|finding| {
        (include_hidden_diagnostics && finding.diagnostic.severity != Severity::Style)
            || !options.is_ignored(finding.diagnostic.code)
    });
    findings.sort_by_key(|finding| finding.diagnostic.offset);
    findings
}

fn check(source: &str, styles: Option<(&LintOptions, &mut Vec<Finding>)>) -> Vec<Diagnostic> {
    let tokens = lex_with_delimiter_recovery(source);
    let commands = commands_from_tokens(&tokens);
    let mut diagnostics: Vec<_> = tokens
        .iter()
        .enumerate()
        .filter_map(|(index, t)| {
            let (severity, code, message) = match t.kind {
                TokenKind::UnterminatedString => (
                    string_severity(source, &tokens, &commands, index),
                    "ST001",
                    "Unterminated string literal",
                ),
                TokenKind::UnterminatedBlockComment => {
                    (Severity::Error, "ST002", "Unterminated block comment")
                }
                TokenKind::UnterminatedLocalMacro
                | TokenKind::UnterminatedGlobalMacro
                | TokenKind::GlobalMacro => return macros::check(source, t, &tokens[index + 1..]),
                _ => return None,
            };
            Some(Diagnostic {
                severity,
                code,
                message,
                offset: t.span.start,
            })
        })
        .collect();
    let braces = brace_blocks_from_commands(source, &tokens, &commands);
    brackets::check(source, &tokens, &commands, &braces, &mut diagnostics);
    continuations::check(&tokens, &commands, &mut diagnostics);
    let programs = program_blocks_from_commands(source, &tokens, &commands);
    if let Some((options, styles)) = styles {
        let raw_arguments = protected::raw_arguments(source, &tokens, &commands, &programs);
        local_scope::check(
            source,
            &tokens,
            &commands,
            &programs,
            &raw_arguments,
            &mut diagnostics,
        );
        missing_filter::check(source, &tokens, &commands, &raw_arguments, &mut diagnostics);
        random_seed::check(
            source,
            &tokens,
            &commands,
            &braces,
            &programs,
            &raw_arguments,
            &mut diagnostics,
        );
        indentation::check(
            source, &tokens, &commands, &braces, &programs, options, styles,
        );
        commas::check(source, &tokens, &commands, styles);
        inline_spacing::check(source, &tokens, &commands, &raw_arguments, styles);
        trailing_whitespace::check(source, &tokens, &commands, styles);
        protected::retain_safe_edits(source, &tokens, &commands, &raw_arguments, styles);
        if !options.is_ignored("ST024") {
            let long_lines = line_length::check(source, &tokens, options, styles);
            styles.extend(long_lines);
        }
        format_markers::check(source, &tokens, styles, &mut diagnostics);
    }
    for block in programs.blocks {
        if block.close.is_none() {
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                code: "ST008",
                message: "Missing 'end' for program definition",
                offset: block.open.start,
            });
        }
    }
    diagnostics
}
