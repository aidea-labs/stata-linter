use stata_syntax::{Command, Delimiter, Span, Token, TokenKind::*};

use crate::{Diagnostic, Finding, Severity, TextEdit, is_display_warning, operator_spacing};

// Whitespace next to a comma belongs to ST015. Keep line breaks, comments,
// terminators and opaque regions out of the set of code endpoints.
fn is_code(source: &str, token: &Token) -> bool {
    matches!(
        token.kind,
        Word | Number
            | MissingValue
            | String
            | LocalMacro
            | GlobalMacro
            | Operator
            | LeftParen
            | RightParen
            | LeftBracket
            | RightBracket
            | LeftBrace
            | RightBrace
            | Colon
    ) || (token.kind == Other && &source[token.span.start..token.span.end] == "%")
}

// An arbitrary ado can read `0' verbatim. Only assume structured arguments for
// recognized commands, including their supported abbreviations. A longer name
// such as reghdfe must not inherit the rules for reg.
fn structured_arguments(name: &str) -> bool {
    const ABBREVIATIONS: &[(&str, usize)] = &[
        ("describe", 1),
        ("display", 2),
        ("format", 3),
        ("forvalues", 4),
        ("generate", 1),
        ("global", 3),
        ("graph", 2),
        ("input", 3),
        ("list", 1),
        ("local", 3),
        ("matrix", 3),
        ("program", 2),
        ("regress", 3),
        ("rename", 3),
        ("scatter", 2),
        ("summarize", 2),
        ("tabulate", 3),
        ("twoway", 2),
    ];
    const COMMANDS: &[&str] = &[
        "append",
        "args",
        "assert",
        "bsample",
        "clear",
        "codebook",
        "collapse",
        "compress",
        "contract",
        "correlate",
        "count",
        "decode",
        "destring",
        "drop",
        "duplicates",
        "egen",
        "encode",
        "end",
        "estimates",
        "exit",
        "export",
        "gettoken",
        "gsort",
        "histogram",
        "import",
        "isid",
        "ivregress",
        "keep",
        "levelsof",
        "lfit",
        "line",
        "logit",
        "margins",
        "marginsplot",
        "marksample",
        "merge",
        "mixed",
        "order",
        "plot",
        "predict",
        "preserve",
        "probit",
        "recode",
        "replace",
        "reshape",
        "restore",
        "sample",
        "save",
        "scalar",
        "set",
        "sort",
        "syntax",
        "sysuse",
        "table",
        "tabstat",
        "tempfile",
        "tempname",
        "tempvar",
        "test",
        "tostring",
        "tsset",
        "ttest",
        "unab",
        "use",
        "version",
        "webuse",
        "xtreg",
        "xtset",
    ];
    COMMANDS.contains(&name)
        || ABBREVIATIONS
            .iter()
            .any(|&(full, min)| name.len() >= min && full.starts_with(name))
}

pub(super) fn has_free_text(source: &str, name: Span, code: &[Token]) -> bool {
    let mut args = code
        .iter()
        .filter(|t| t.span.start >= name.end && is_code(source, t))
        .map(|t| &source[t.span.start..t.span.end]);
    match &source[name.start..name.end] {
        // A one-line conditional can run an arbitrary command.
        "if" | "else" | "while" => code
            .iter()
            .rfind(|t| t.kind != Semicolon)
            .is_none_or(|t| t.kind != LeftBrace),
        s if s.len() >= 3
            && ["return", "ereturn", "sreturn"]
                .iter()
                .any(|name| name.starts_with(s)) =>
        {
            args.next().is_some_and(|s| "local".starts_with(s))
        }
        // A literal list may contain arbitrary text. A named list is code.
        s if s.len() >= 4 && "foreach".starts_with(s) => args.nth(1) != Some("of"),
        s if s.len() >= 3 && "label".starts_with(s) => {
            let Some(subcommand) = args.next() else {
                return false;
            };
            if "variable".starts_with(subcommand) {
                args.next();
            } else if !"data".starts_with(subcommand) {
                return false;
            }
            args.next()
                .is_some_and(|s| !s.starts_with('"') && !s.starts_with("`\""))
        }
        name => !structured_arguments(name),
    }
}

pub(super) fn check(
    source: &str,
    tokens: &[Token],
    commands: &[Command],
    raw_arguments: &[bool],
    findings: &mut Vec<Finding>,
) {
    let mut mode = Delimiter::Newline;
    for (command, &raw) in commands.iter().zip(raw_arguments) {
        let code = &tokens[command.token_range.clone()];
        if let Delimit(delimiter) = code[0].kind {
            mode = delimiter;
            continue;
        }
        let Some(head) = command.head(source, tokens) else {
            continue;
        };
        if (mode == Delimiter::Semicolon && code.last().unwrap().kind != Semicolon)
            || code.iter().any(|t| t.kind.is_mata() || t.kind.is_python())
            || raw
        {
            continue;
        }

        // The gap before the first literal macro token separates the name
        // from its value. From that token onwards whitespace can be data.
        let literal = command.macro_text(source, tokens);
        let operators = if literal.is_none() {
            operator_spacing::offsets(source, tokens, command, head.name)
        } else {
            Vec::new()
        };
        let dynamic_end = crate::protected::dynamic_simulate_end(source, &head);
        let mut visible = code.iter().filter(|t| t.kind != Whitespace).peekable();
        while let Some(left) = visible.next() {
            if dynamic_end.is_some_and(|end| left.span.start < end) {
                continue;
            }
            if literal.is_some_and(|text| left.span.start >= text.start)
                || matches!(left.kind, UnterminatedLocalMacro | UnterminatedGlobalMacro)
                || (left.kind == Other && source[left.span.start..].starts_with('`'))
                || (left.kind == Operator && source[left.span.start..].starts_with("//"))
                // An unparsed prefix can introduce another command, including a macro definition.
                || (left.kind == Colon && left.span.start >= head.name.end)
            {
                break;
            }
            if !is_code(source, left) {
                continue;
            }
            let Some(right) = visible.peek().copied() else {
                break;
            };
            // A missing closing quote in display leaves the opening boundary known.
            if !(is_code(source, right)
                || right.kind == ContinuationComment
                || is_display_warning(source, head.name, right))
            {
                continue;
            }
            // Visit each gap once, giving operator spacing priority over ST016.
            let span = Span {
                start: left.span.end,
                end: right.span.start,
            };
            let actual = &source[span.start..span.end];
            if actual == " " || !actual.bytes().all(|b| matches!(b, b' ' | b'\t')) {
                continue;
            }
            let is_binary =
                |t: &Token| t.kind == Operator && operators.binary_search(&t.span.start).is_ok();
            let (code, message) = if is_binary(right) {
                ("ST017", "Use one space before the operator")
            } else if is_binary(left) && right.kind != ContinuationComment {
                ("ST017", "Use one space after the operator")
            } else if !actual.is_empty() {
                ("ST016", "Use one space between code elements")
            } else {
                continue;
            };
            findings.push(Finding {
                diagnostic: Diagnostic {
                    severity: Severity::Style,
                    code,
                    message: message.into(),
                    offset: span.start,
                },
                edit: Some(TextEdit {
                    span,
                    replacement: " ".to_owned(),
                }),
            });
        }
    }
}
