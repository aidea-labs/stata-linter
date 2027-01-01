mod manual;
mod plots;

use std::{collections::HashSet, ops::Range};

use stata_lint::{Finding, LintOptions, WrapMode};
use stata_syntax::{
    Command, Delimiter, Span, Token, TokenKind, abbreviations, commands_from_tokens, lex,
    program_blocks_from_commands,
};

const CONTINUATION: &str = " ///";

struct Layout<'a> {
    options: &'a LintOptions,
    indent: usize,
    marker: &'static str,
}

fn estimator(name: &str) -> bool {
    matches!(name, "regress" | "ivregress" | "logit" | "probit" | "xtreg")
}

fn logical_command(name: &str) -> bool {
    matches!(
        name,
        "generate" | "replace" | "assert" | "if" | "while" | "else"
    )
}

fn varlist_command(name: &str) -> bool {
    estimator(name)
        || matches!(
            name,
            "list"
                | "summarize"
                | "describe"
                | "correlate"
                | "keep"
                | "drop"
                | "order"
                | "sort"
                | "gsort"
                | "isid"
                | "tabstat"
                | "codebook"
                | "compress"
                | "contract"
                | "destring"
                | "tostring"
        )
}

// A command's span excludes leading and trailing comments. Require an isolated
// command, and use this line's terminator or the preceding one at EOF.
fn line<'a>(source: &'a str, tokens: &[Token], command: &Command) -> Option<(usize, &'a str)> {
    let mut before = tokens[..command.token_range.start]
        .iter()
        .rev()
        .skip_while(|t| t.kind == TokenKind::Whitespace);
    let previous = before.next();
    let next = tokens[command.token_range.end..]
        .iter()
        .find(|t| t.kind != TokenKind::Whitespace);
    if previous.is_some_and(|t| t.kind != TokenKind::Newline)
        || next.is_some_and(|t| t.kind != TokenKind::Newline)
        || before
            .next()
            .is_some_and(|t| t.kind == TokenKind::ContinuationComment)
    {
        return None;
    }
    let start = previous.map_or(0, |t| t.span.end);
    let ending = next
        .or_else(|| {
            tokens[command.token_range.clone()]
                .iter()
                .rfind(|t| t.kind == TokenKind::Newline)
        })
        .or(previous)
        .map_or("\n", |t| &source[t.span.start..t.span.end]);
    Some((start, ending))
}

fn horizontal_space(text: &str) -> bool {
    text.bytes().all(|b| matches!(b, b' ' | b'\t'))
}

// Give the existing planners just the command body. Preserve the original
// semicolon and replace only the whitespace immediately before it.
fn split_terminator(source: &str, tokens: &[Token], command: &mut Command) -> Option<Span> {
    let (last, body) = tokens[command.token_range.clone()].split_last()?;
    if last.kind != TokenKind::Semicolon {
        return None;
    }
    let index = body
        .iter()
        .rposition(|t| !matches!(t.kind, TokenKind::Whitespace | TokenKind::Newline))?;
    let gap = Span {
        start: body[index].span.end,
        end: last.span.start,
    };
    if !source[gap.start..gap.end]
        .bytes()
        .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
    {
        return None;
    }
    command.span.end = gap.start;
    command.token_range.end = command.token_range.start + index + 1;
    Some(gap)
}

// Only the top-level gaps inside the argument list can separate variables.
// The first part includes the command and any prefixes.
fn variables(
    source: &str,
    code: &[Token],
    args: Span,
    mut start: usize,
    name: &str,
) -> Option<Vec<Span>> {
    use TokenKind::*;

    let text = |token: Token| &source[token.span.start..token.span.end];
    let joins = |token| matches!(text(token), "." | "#" | "##" | "-" | "+");
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut method = name == "ivregress";
    for (i, &token) in code.iter().enumerate() {
        if token.span.start < args.start || token.span.end > args.end {
            continue;
        }
        match token.kind {
            LeftParen | LeftBracket => depth += 1,
            RightParen | RightBracket => depth = depth.checked_sub(1)?,
            _ if depth > 0 => {}
            Whitespace => {
                // Keep the estimation method and dependent variable together.
                if method {
                    method = false;
                    continue;
                }
                // gsort signs start a new variable. A range dash links both sides.
                if joins(code[i - 1])
                    || (joins(code[i + 1]) && name != "gsort")
                    || !horizontal_space(text(token))
                {
                    continue;
                }
                parts.push(Span {
                    start,
                    end: token.span.start,
                });
                start = token.span.end;
            }
            Word if text(token) == "using" => return None,
            Word | Number | LocalMacro | GlobalMacro => {}
            Operator if text(token) == "+" && name != "gsort" => return None,
            Operator | Other if joins(token) || matches!(text(token), "*" | "?") => {}
            _ => return None,
        }
    }
    parts.push(Span {
        start,
        end: args.end,
    });
    Some(parts)
}

// The span starts at the keyword or assignment sign introducing the expression.
// Keep it with the first operand and each logical operator with its left operand.
fn expression_parts(source: &str, code: &[Token], span: Span, parts: &mut Vec<Span>) -> Option<()> {
    use TokenKind::*;

    let mut expression = code
        .iter()
        .filter(|t| t.span.start > span.start && t.span.end <= span.end && t.kind != Whitespace)
        .peekable();
    let mut start = span.start;
    let mut depth = 0usize;
    let mut operand = false;
    while let Some(token) = expression.next() {
        match token.kind {
            // An inline macro expression can contain its own logical operators.
            Other if &source[token.span.start..token.span.end] == "`" => return None,
            LeftParen | LeftBracket | LeftBrace => depth += 1,
            RightParen | RightBracket | RightBrace => {
                depth = depth.checked_sub(1)?;
                operand = true;
            }
            Operator if depth == 0 => {
                let op = &source[token.span.start..token.span.end];
                if !operand && !matches!(op, "-" | "+" | "!" | "~") {
                    return None;
                }
                if matches!(op, "&" | "|") {
                    let next = expression.peek()?.span.start;
                    if !horizontal_space(&source[token.span.end..next]) {
                        return None;
                    }
                    parts.push(Span {
                        start,
                        end: token.span.end,
                    });
                    start = next;
                }
                operand = false;
            }
            _ => operand = true,
        }
    }
    if depth != 0 || !operand {
        return None;
    }
    parts.push(Span {
        start,
        end: span.end,
    });
    Some(())
}

// Only a literal assignment target or a known condition introduces an
// expression. A one-line programming "if" can instead contain another command.
fn logical_body(source: &str, code: &[Token], head: Span, args: Option<Span>) -> Option<Span> {
    use TokenKind::*;

    let text = |span: Span| &source[span.start..span.end];
    let name = abbreviations::command(text(head));
    let mut body = code
        .iter()
        .filter(|t| t.span.start >= head.end && t.kind != Whitespace);
    if matches!(name, "if" | "while" | "else") {
        let open = body.next_back()?;
        let keyword = if name == "else" {
            body.next().filter(|t| text(t.span) == "if")?.span
        } else {
            head
        };
        return (open.kind == LeftBrace).then_some(Span {
            start: keyword.start,
            end: open.span.start,
        });
    }
    let end = args?.end;
    if name == "assert" {
        return Some(Span {
            start: head.start,
            end,
        });
    }
    let first = body.next().filter(|t| t.kind == Word)?;
    let mut assignment = body.next()?;
    if assignment.kind == Word && name != "replace" {
        let storage = text(first.span);
        if !matches!(
            storage,
            "byte" | "int" | "long" | "float" | "double" | "strL"
        ) && storage
            .strip_prefix("str")
            .is_none_or(|n| n.parse::<u16>().is_err())
        {
            return None;
        }
        assignment = body.next()?;
    }
    (text(assignment.span) == "=" && assignment.span.end < end).then_some(Span {
        start: assignment.span.start,
        end,
    })
}

// Only use qualifier boundaries when the parser accounts for the entire
// tail between the variable list and the main comma, in source order.
fn qualifiers(source: &str, tokens: &[Token], command: &Command, tail: Span) -> Option<Vec<Span>> {
    let mut parts = Vec::new();
    if horizontal_space(source.get(tail.start..tail.end)?) {
        return Some(parts);
    }
    let filter = command.if_qualifier(source, tokens);
    let mut clauses = [
        filter,
        command.in_qualifier(source, tokens),
        command.weight_qualifier(source, tokens),
    ];
    clauses.sort_unstable_by_key(|span| span.map(|s| s.start));
    let mut end = tail.start;
    for clause in clauses.into_iter().flatten() {
        if !horizontal_space(source.get(end..clause.start)?) {
            return None;
        }
        if Some(clause) == filter {
            expression_parts(
                source,
                &tokens[command.token_range.clone()],
                clause,
                &mut parts,
            )?;
        } else {
            parts.push(clause);
        }
        end = clause.end;
    }
    horizontal_space(source.get(end..tail.end)?).then_some(parts)
}

fn parts(
    source: &str,
    tokens: &[Token],
    command: &Command,
    start: usize,
    head: Span,
) -> Option<(Vec<Span>, Range<usize>)> {
    let name = abbreviations::command(&source[head.start..head.end]);
    let list = command.options(source, tokens);
    let body = Span {
        start,
        end: list
            .as_ref()
            .map_or(command.span.end, |list| list.comma.end),
    };
    let code = &tokens[command.token_range.clone()];
    let args = command.arguments(source, tokens);
    let tail = Span {
        start: args.map_or(head.end, |args| args.end),
        end: list
            .as_ref()
            .map_or(command.span.end, |list| list.comma.start),
    };
    let (mut parts, first_qualifier) = if logical_command(name) {
        let expression = logical_body(source, code, head, args)?;
        let mut parts = Vec::new();
        expression_parts(source, code, expression, &mut parts)?;
        parts[0].start = start;
        let first = parts.len();
        if args.is_some() {
            parts.extend(qualifiers(source, tokens, command, tail)?);
        }
        // Leave plain arithmetic, isolated comparisons and nested logic alone.
        if !parts
            .iter()
            .any(|part| source[..part.end].ends_with(['&', '|']))
        {
            return None;
        }
        (parts, first)
    } else if let Some(args) = args
        && let Some(mut parts) = variables(source, code, args, start, name)
    {
        let first = parts.len();
        // Leave an ambiguous tail attached to the last variable as before.
        if let Some(clauses) = qualifiers(source, tokens, command, tail) {
            parts.extend(clauses);
        }
        (parts, first)
    } else if args.is_none()
        && let Some(mut clauses) = qualifiers(source, tokens, command, tail)
        && !clauses.is_empty()
    {
        // With no varlist, keep the command and the first qualifier together.
        clauses[0].start = start;
        (clauses, 0)
    } else if estimator(name) {
        // Preserve option-only wrapping for existing estimation commands.
        (vec![body], 1)
    } else {
        return None;
    };
    parts.last_mut()?.end = body.end;
    let first_option = parts.len();
    let qualifiers = first_qualifier..first_option;
    let Some(list) = list else {
        return (parts.len() > 1).then_some((parts, qualifiers));
    };
    // Command::options can recover partial lists. Reject any unparsed text
    // between or after items, even when the variable list could be split.
    let mut end = list.comma.end;
    for item in list.items {
        let gap = &source[end..item.span.start];
        if (gap.is_empty() && end != list.comma.end) || !horizontal_space(gap) {
            return None;
        }
        parts.push(item.span);
        end = item.span.end;
    }
    (parts.len() > first_option && end == command.span.end).then_some((parts, qualifiers))
}

// Reserve space for the marker except at the very end of the command.
fn row_end(
    source: &str,
    parts: &[Span],
    range: Range<usize>,
    mut column: usize,
    layout: &Layout<'_>,
) -> Option<usize> {
    let options = layout.options;
    let limit = options.line_length.get();
    let mut cursor = parts[range.start].start;
    let mut best = None;
    for i in range {
        column = source[cursor..parts[i].end]
            .chars()
            .fold(column, |col, ch| {
                options.indent_width.advance_column(col, ch)
            });
        if column > limit {
            break;
        }
        if i + 1 == parts.len() || column + layout.marker.len() <= limit {
            best = Some(i + 1);
        }
        cursor = parts[i].end;
    }
    best
}

// Plan the whole command before making any edits.
fn breaks(
    source: &str,
    parts: &[Span],
    qualifiers: Range<usize>,
    layout: &Layout<'_>,
) -> Option<Vec<(Span, usize)>> {
    let structural = layout.options.wrap == WrapMode::Structural;
    let mut gaps = Vec::new();
    let mut first = 0;
    loop {
        let end = if structural && qualifiers.end > 0 && (first == 0 || qualifiers.contains(&first))
        {
            qualifiers.end
        } else if structural && !qualifiers.is_empty() && first < qualifiers.start {
            qualifiers.start
        } else {
            parts.len()
        };
        let column = if first == 0 { 0 } else { layout.indent };
        let mut next = row_end(source, parts, first..end, column, layout)?;
        if next == parts.len() {
            return Some(gaps);
        }
        // Prefer the outer comma on the first line. When it cannot fit, start
        // the sample on its own line instead of splitting a filter prematurely.
        if structural && first < qualifiers.start && qualifiers.contains(&next) {
            next = qualifiers.start;
        }
        first = next;
        gaps.push((
            Span {
                start: parts[first - 1].end,
                end: parts[first].start,
            },
            layout.indent,
        ));
    }
}

pub(super) fn apply(
    source: &str,
    findings: &[Finding],
    options: &LintOptions,
) -> Option<(String, Vec<usize>)> {
    if options.wrap == WrapMode::Report || options.is_ignored("ST024") {
        return None;
    }
    // Use the lint result so that format locks and opaque regions apply here too.
    let mut long = findings
        .iter()
        .filter(|f| f.diagnostic.code == "ST024")
        .map(|f| f.diagnostic.offset)
        .peekable();
    long.peek()?;
    let tokens = lex(source);
    let commands = commands_from_tokens(&tokens);
    let programs = program_blocks_from_commands(source, &tokens, &commands);
    let defined: HashSet<_> = programs
        .blocks
        .iter()
        .map(|block| &source[block.name.start..block.name.end])
        .collect();
    let mut output = String::new();
    let mut markers = Vec::new();
    let mut cursor = 0;
    let mut mode = Delimiter::Newline;
    for (mut command, depth) in commands.into_iter().zip(programs.command_depths) {
        if let TokenKind::Delimit(delimiter) = tokens[command.token_range.start].kind {
            mode = delimiter;
            continue;
        }
        while long.next_if(|&pos| pos < command.span.start).is_some() {}
        let Some(&offset) = long.peek() else { break };
        if offset >= command.span.end {
            continue;
        }
        let Some(head) = command.head_with_programs(source, &tokens, |word| defined.contains(word))
        else {
            continue;
        };
        let spelling = &source[head.name.start..head.name.end];
        if defined.contains(spelling) {
            continue;
        }
        let name = abbreviations::command(spelling);
        let plot = plots::is_candidate(name);
        if !(varlist_command(name) || logical_command(name) || plot) {
            continue;
        }
        let Some((start, newline)) = line(source, &tokens, &command) else {
            continue;
        };
        let original = &tokens[command.token_range.clone()];
        let multiline = original.iter().any(|t| t.kind == TokenKind::Newline);
        let command_end = command.span.end;
        let terminator = if mode == Delimiter::Semicolon {
            let Some(gap) = split_terminator(source, &tokens, &mut command) else {
                continue;
            };
            Some(gap)
        } else {
            None
        };
        let code = &tokens[command.token_range.clone()];
        if code.iter().any(|t| {
            matches!(
                t.kind,
                TokenKind::Semicolon
                    | TokenKind::BlockComment
                    | TokenKind::SlashComment
                    | TokenKind::StarComment
            ) || (t.kind == TokenKind::Colon && t.span.start >= head.name.end)
                || (t.kind == TokenKind::Operator && source[t.span.start..].starts_with("//"))
                // A semicolon-delimited string may contain its own newlines.
                || (t.kind != TokenKind::Newline && source[t.span.start..t.span.end].contains(['\r', '\n']))
                || (multiline && t.kind == TokenKind::Other && source[t.span.start..].starts_with('`'))
        }) {
            continue;
        }
        let base = depth * options.indent_width.get();
        let layout = Layout {
            options,
            indent: base + options.indent_width.get(),
            marker: if terminator.is_some() {
                ""
            } else {
                CONTINUATION
            },
        };
        let gaps = if multiline {
            manual::breaks(
                source,
                code,
                start,
                plot,
                terminator,
                &layout,
                std::iter::from_fn(|| long.next_if(|&pos| pos < command_end)),
            )
        } else if plot {
            plots::breaks(source, code, start, head.name, &layout)
        } else {
            parts(source, &tokens, &command, start, head.name)
                .and_then(|(parts, qualifiers)| breaks(source, &parts, qualifiers, &layout))
        };
        let Some(mut gaps) = gaps else {
            continue;
        };
        if !multiline && let Some(gap) = terminator {
            gaps.push((gap, base));
        }
        let mut endings = original
            .iter()
            .filter(|t| t.kind == TokenKind::Newline)
            .peekable();
        for (gap, indent) in gaps {
            output.push_str(&source[cursor..gap.start]);
            if !layout.marker.is_empty() {
                markers.push(output.len() + 1);
                output.push_str(layout.marker);
            }
            while endings.next_if(|t| t.span.end <= gap.start).is_some() {}
            let ending = endings
                .peek()
                .map_or(newline, |t| &source[t.span.start..t.span.end]);
            output.push_str(ending);
            output.extend(std::iter::repeat_n(' ', indent));
            cursor = gap.end;
        }
    }
    if cursor == 0 {
        return None;
    }
    output.push_str(&source[cursor..]);
    Some((output, markers))
}
