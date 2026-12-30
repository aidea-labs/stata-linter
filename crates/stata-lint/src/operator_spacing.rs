use stata_syntax::{Command, Span, Token, TokenKind::*};

fn text(source: &str, token: Token) -> &str {
    &source[token.span.start..token.span.end]
}

fn operand_start(token: Token) -> bool {
    matches!(
        token.kind,
        Word | Number | MissingValue | String | LocalMacro | GlobalMacro | LeftParen
    )
}

enum Context {
    Assignment,
    Condition,
    Display,
}

// A sign after an operator, opening delimiter or comma belongs to its operand.
// Leave it attached, even when inserting a space after the preceding operator.
fn expression(source: &str, code: &[Token], context: Context, offsets: &mut Vec<usize>) {
    for (index, triple) in code.windows(3).enumerate() {
        let (left, op, right) = (triple[0], triple[1], triple[2]);
        if op.kind != Operator
            || !matches!(
                left.kind,
                Word | Number
                    | MissingValue
                    | String
                    | LocalMacro
                    | GlobalMacro
                    | RightParen
                    | RightBracket
            )
        {
            continue;
        }
        match text(source, op) {
            "=" if matches!(context, Context::Assignment) && index == 0 => {}
            // A display directive or another output item may precede -2.
            "+" | "-"
                if matches!(context, Context::Display)
                    && left.span.end < op.span.start
                    && op.span.end == right.span.start =>
            {
                continue;
            }
            "+" | "-" | "*" | "/" | "^" | "==" | "!=" | "~=" | "<" | ">" | "<=" | ">=" | "&"
            | "|" => {}
            _ => continue,
        }
        if operand_start(right)
            || (right.kind == Operator
                && matches!(text(source, right), "-" | "+" | "!" | "~")
                && code.get(index + 3).is_some_and(|t| operand_start(*t)))
        {
            offsets.push(op.span.start);
        }
    }
}

fn in_span(code: &[Token], span: Span) -> &[Token] {
    let start = code.partition_point(|t| t.span.start < span.start);
    let end = code.partition_point(|t| t.span.end <= span.end);
    &code[start..end]
}

fn filter(
    source: &str,
    tokens: &[Token],
    command: &Command,
    code: &[Token],
    offsets: &mut Vec<usize>,
) {
    if let Some(span) = command.if_qualifier(source, tokens) {
        // Exclude the keyword so that "if -x" cannot look like subtraction.
        expression(
            source,
            &in_span(code, span)[1..],
            Context::Condition,
            offsets,
        );
    }
}

fn plot_filter(source: &str, plot: &[Token], offsets: &mut Vec<usize>) {
    let Some(first) = plot.first() else { return };
    let command = Command {
        span: Span {
            start: first.span.start,
            end: plot.last().unwrap().span.end,
        },
        token_range: 0..plot.len(),
    };
    filter(source, plot, &command, plot, offsets);
}

// Each parenthesized or pipe-separated plot has its own qualifiers and
// options. Only split at the outer level, keeping nested calls intact.
fn plots(source: &str, code: &[Token], offsets: &mut Vec<usize>) {
    let grouped = code.first().is_some_and(|t| t.kind == LeftParen);
    let mut start = 0;
    let mut depth = 0usize;
    for (i, token) in code.iter().enumerate() {
        match token.kind {
            LeftParen => depth += 1,
            RightParen if depth == 0 => return,
            RightParen => {
                depth -= 1;
                if grouped && depth == 0 {
                    plot_filter(source, &code[start + 1..i], offsets);
                    start = i + 1;
                    if !code.get(start).is_some_and(|t| t.kind == LeftParen) {
                        return;
                    }
                }
            }
            Operator
                if !grouped
                    && depth == 0
                    && i >= start
                    && source[token.span.start..].starts_with("||") =>
            {
                plot_filter(source, &code[start..i], offsets);
                start = i + 2;
            }
            _ => {}
        }
    }
    if !grouped && start > 0 && start < code.len() {
        plot_filter(source, &code[start..], offsets);
    }
}

// Only expression contexts establish that '*' and '-' are arithmetic, rather
// than variable-list syntax. Keep options, observation ranges and weights out.
pub(super) fn offsets(source: &str, tokens: &[Token], command: &Command, name: Span) -> Vec<usize> {
    let mut offsets = Vec::new();
    let tail = &tokens[command.token_range.clone()];
    if !tail.iter().any(|t| t.kind == Operator) {
        return offsets;
    }
    let code: Vec<_> = tail
        .iter()
        .copied()
        .filter(|t| {
            t.span.start >= name.end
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
    if code.iter().any(|t| {
        matches!(
            t.kind,
            Colon | UnterminatedString | UnterminatedLocalMacro | UnterminatedGlobalMacro
        ) || (t.kind == Other && text(source, *t) == "`")
            || (t.kind == Operator && source[t.span.start..].starts_with("//"))
    }) {
        return offsets;
    }
    let name = &source[name.start..name.end];
    let abbreviated = |full: &str, min| name.len() >= min && full.starts_with(name);
    if matches!(name, "if" | "while" | "else") {
        if let Some((last, mut condition)) = code.split_last()
            && last.kind == LeftBrace
        {
            if name == "else" && condition.first().is_some_and(|t| text(source, *t) == "if") {
                condition = &condition[1..];
            }
            expression(source, condition, Context::Condition, &mut offsets);
        }
        return offsets;
    }
    if abbreviated("twoway", 2) {
        plots(source, &code, &mut offsets);
    } else if abbreviated("graph", 2)
        && let Some((kind, body)) = code.split_first()
        && "twoway".starts_with(text(source, *kind))
    {
        plots(source, body, &mut offsets);
    } else if abbreviated("generate", 3)
        || matches!(name, "replace" | "egen" | "scalar")
        || abbreviated("local", 3)
        || abbreviated("global", 3)
    {
        if let Some(span) = command.arguments(source, tokens) {
            let args = in_span(&code, span);
            if let Some(index) = args.iter().position(|t| text(source, *t) == "=")
                && index > 0
                && args[..index]
                    .iter()
                    .all(|t| matches!(t.kind, Word | Number | LocalMacro | GlobalMacro))
            {
                // egen functions can take a varlist, e.g. rowtotal(a-b).
                let end = if name == "egen" {
                    (index + 2).min(args.len())
                } else {
                    args.len()
                };
                expression(
                    source,
                    &args[index - 1..end],
                    Context::Assignment,
                    &mut offsets,
                );
            }
        }
    } else if (abbreviated("display", 2) || name == "assert")
        && let Some(span) = command.arguments(source, tokens)
    {
        let args = in_span(&code, span);
        if !args.iter().any(|t| text(source, *t) == "%") {
            let context = if name == "assert" {
                Context::Condition
            } else {
                Context::Display
            };
            expression(source, args, context, &mut offsets);
        }
    }
    filter(source, tokens, command, &code, &mut offsets);
    offsets
}
