use std::collections::HashSet;

use stata_syntax::{Command, Token, TokenKind::*, abbreviations};

use crate::{Diagnostic, Severity};

fn text(source: &str, token: Token) -> &str {
    &source[token.span.start..token.span.end]
}

fn operand(source: &str, code: &mut impl Iterator<Item = Token>) -> Option<Token> {
    let token = code.next()?;
    match token.kind {
        Word | Number | MissingValue | String => Some(token),
        Operator if matches!(text(source, token), "+" | "-") => {
            code.next().filter(|t| t.kind == Number)
        }
        _ => None,
    }
}

// Accept complete conjunctions only. A guard in another branch of an OR,
// inside a function, or behind a macro may not apply to a comparison.
fn comparisons(
    source: &str,
    code: impl Iterator<Item = Token>,
) -> Option<impl Iterator<Item = usize>> {
    let mut code = code.peekable();
    let mut guarded = HashSet::new();
    let mut candidates = Vec::new();
    let mut depth = 0usize;
    loop {
        while code.next_if(|t| t.kind == LeftParen).is_some() {
            depth += 1;
        }
        if code
            .next_if(|t| matches!(text(source, *t), "!" | "~"))
            .is_some()
        {
            if !matches!(text(source, code.next()?), "missing" | "mi")
                || code.next()?.kind != LeftParen
            {
                return None;
            }
            loop {
                guarded.insert(text(source, code.next().filter(|t| t.kind == Word)?));
                match code.next()?.kind {
                    Comma => continue,
                    RightParen => break,
                    _ => return None,
                }
            }
        } else {
            let left = operand(source, &mut code)?;
            let operator = code.next()?;
            let right = operand(source, &mut code)?;
            let op = text(source, operator);
            let (variable, bound, is_lower_bound) = match (left.kind, right.kind) {
                (Word, Number | MissingValue | String) => (left, right, matches!(op, ">" | ">=")),
                (Number | MissingValue | String, Word) => (right, left, matches!(op, "<" | "<=")),
                _ => return None,
            };
            let name = text(source, variable);
            match (bound.kind, op) {
                (Number, _) if is_lower_bound => {
                    if !matches!(name, "_n" | "_N" | "_rc" | "_pi") {
                        candidates.push((name, operator.span.start));
                    }
                }
                (Number, "<" | "<=" | ">" | ">=" | "==") => {
                    guarded.insert(name);
                }
                // Only a strict upper bound at . excludes all 27 missing values.
                (MissingValue, "<" | ">") if !is_lower_bound && text(source, bound) == "." => {
                    guarded.insert(name);
                }
                (MissingValue, "<" | "<=" | ">" | ">=" | "==")
                | (String, "==")
                | (_, "!=" | "~=") => {}
                _ => return None,
            }
        }
        while code.next_if(|t| t.kind == RightParen).is_some() {
            depth = depth.checked_sub(1)?;
        }
        let Some(next) = code.next() else { break };
        if text(source, next) != "&" {
            return None;
        }
    }
    if depth != 0 {
        return None;
    }
    Some(
        candidates
            .into_iter()
            .filter_map(move |(name, offset)| (!guarded.contains(name)).then_some(offset)),
    )
}

pub(super) fn check(
    source: &str,
    tokens: &[Token],
    commands: &[Command],
    raw_arguments: &[Option<crate::protected::RawArguments>],
    diagnostics: &mut Vec<Diagnostic>,
) {
    for (command, raw) in commands.iter().zip(raw_arguments) {
        if raw.is_some() {
            continue;
        }
        let code = &tokens[command.token_range.clone()];
        if !code
            .iter()
            .any(|t| t.kind == Operator && matches!(text(source, *t), "<" | "<=" | ">" | ">="))
        {
            continue;
        }
        let Some(span) = command.if_qualifier(source, tokens) else {
            continue;
        };
        let Some(head) = command.head(source, tokens) else {
            continue;
        };
        let name = &source[head.name.start..head.name.end];
        if abbreviations::command(name) == "display"
            || code.iter().any(|t| {
                t.kind == Colon && t.span.start >= head.name.end && t.span.start < span.start
            })
        {
            continue;
        }
        let condition = code.iter().copied().filter(|t| {
            t.span.start > span.start
                && t.span.end <= span.end
                && !matches!(
                    t.kind,
                    Whitespace | Newline | ContinuationComment | BlockComment | SlashComment
                )
        });
        let Some(offsets) = comparisons(source, condition) else {
            continue;
        };
        diagnostics.extend(offsets.map(|offset| Diagnostic {
            severity: Severity::Warning,
            code: "ST020",
            message: "Numeric missing values pass this comparison. To exclude them, add '< .' or '!missing()' for the same variable",
            offset,
        }));
    }
}
