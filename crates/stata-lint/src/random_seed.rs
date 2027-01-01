use stata_syntax::{BraceBlocks, Command, PrefixKind, ProgramBlocks, Span, Token, TokenKind::*};

use crate::{Diagnostic, Severity};

fn text(source: &str, token: Token) -> &str {
    &source[token.span.start..token.span.end]
}

fn sets_seed(source: &str, args: &[Token]) -> bool {
    let [setting, value] = args else {
        return false;
    };
    match text(source, *setting) {
        // Accept an explicit macro argument without attempting to expand it.
        "seed" => {
            matches!(value.kind, LocalMacro | GlobalMacro)
                || (value.kind == Number && text(source, *value).parse::<i32>().is_ok())
        }
        "rngstate" => matches!(value.kind, LocalMacro | GlobalMacro | Word | String),
        _ => false,
    }
}

// Restrict function calls to evaluated expressions. A literal macro value,
// variable list or option such as title(runiform()) is not an expression.
fn expression(
    source: &str,
    tokens: &[Token],
    command: &Command,
    name: &str,
    args: &[Token],
) -> Option<Span> {
    if matches!(name, "if" | "while" | "else") {
        let (last, condition) = args.split_last()?;
        return (last.kind == LeftBrace).then_some(Span {
            start: condition.first()?.span.start,
            end: last.span.start,
        });
    }
    let abbreviated = |full: &str, min| name.len() >= min && full.starts_with(name);
    if abbreviated("display", 2) || name == "assert" {
        return command.arguments(source, tokens);
    }
    if abbreviated("generate", 3)
        || abbreviated("local", 3)
        || abbreviated("global", 3)
        || matches!(name, "replace" | "scalar" | "matrix")
    {
        let span = command.arguments(source, tokens)?;
        let eq = args.iter().position(|t| text(source, *t) == "=")?;
        if eq > 0 && args[eq].span.end < span.end {
            return Some(Span {
                start: args[eq].span.end,
                end: span.end,
            });
        }
    }
    None
}

fn warn(offset: usize) -> Diagnostic {
    Diagnostic {
        severity: Severity::Warning,
        code: "ST021",
        message: "Random results may not be reproducible. Use 'set seed' before the first random draw",
        offset,
    }
}

pub(super) fn check(
    source: &str,
    tokens: &[Token],
    commands: &[Command],
    braces: &BraceBlocks,
    programs: &ProgramBlocks,
    raw_arguments: &[bool],
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut seeded_at = None;
    for (index, command) in commands.iter().enumerate() {
        // A program definition does not run its body. A seed in a conditional
        // block only protects subsequent commands within that block.
        let depth = braces.command_depths[index];
        if programs.command_depths[index] > depth || seeded_at.is_some_and(|level| level <= depth) {
            continue;
        }
        seeded_at = None;
        if raw_arguments[index] {
            continue;
        }

        let code = &tokens[command.token_range.clone()];
        if !code.iter().any(|t| {
            t.kind == Word
                && matches!(
                    text(source, *t),
                    "seed" | "rngstate" | "sample" | "bsample" | "runiform" | "rnormal"
                )
        }) {
            continue;
        }
        let Some(head) = command.head(source, tokens) else {
            continue;
        };
        // Simulations have their own seed option and execute the inner
        // command repeatedly. Until ST021 models that context, retain its
        // existing scope rather than treating a simulated command as direct.
        if head
            .prefixes
            .iter()
            .any(|prefix| prefix.kind == PrefixKind::Simulate)
        {
            continue;
        }
        let name = &source[head.name.start..head.name.end];
        let args: Vec<_> = code
            .iter()
            .copied()
            .filter(|t| {
                t.span.start >= head.name.end
                    && !matches!(
                        t.kind,
                        Whitespace
                            | Newline
                            | BlockComment
                            | SlashComment
                            | ContinuationComment
                            | Semicolon
                    )
            })
            .collect();
        if name == "set" && sets_seed(source, &args) {
            if depth == 0 {
                break;
            }
            seeded_at = Some(depth);
            continue;
        }
        if args.iter().any(|t| {
            matches!(
                t.kind,
                Colon | UnterminatedString | UnterminatedLocalMacro | UnterminatedGlobalMacro
            )
        }) || command.macro_text(source, tokens).is_some()
        {
            continue;
        }
        if name == "bsample"
            || (name == "sample"
                && args
                    .first()
                    .is_some_and(|t| matches!(t.kind, Number | LocalMacro | GlobalMacro)))
        {
            diagnostics.push(warn(head.name.start));
        }
        let expr = expression(source, tokens, command, name, &args);
        let filter = command.if_qualifier(source, tokens);
        for (i, pair) in args.windows(2).enumerate() {
            let token = pair[0];
            if token.kind != Word
                || !matches!(text(source, token), "runiform" | "rnormal")
                || pair[1].kind != LeftParen
                || (i > 0
                    && args[i - 1].span.end == token.span.start
                    && matches!(args[i - 1].kind, LocalMacro | GlobalMacro | Other))
            {
                continue;
            }
            if [expr, filter]
                .into_iter()
                .flatten()
                .any(|s| s.start <= token.span.start && pair[1].span.end < s.end)
            {
                diagnostics.push(warn(token.span.start));
            }
        }
    }
}
