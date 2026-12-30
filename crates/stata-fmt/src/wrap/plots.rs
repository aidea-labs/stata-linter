use super::Layout;
use stata_lint::WrapMode;
use stata_syntax::{Span, Token, TokenKind::*};

fn twoway(name: &str) -> bool {
    name.len() >= 2 && "twoway".starts_with(name)
}

fn graph(name: &str) -> bool {
    name.len() >= 2 && "graph".starts_with(name)
}

fn single_plot(name: &str) -> bool {
    name == "line" || (name.len() >= 2 && "scatter".starts_with(name))
}

pub(super) fn is_candidate(name: &str) -> bool {
    twoway(name) || graph(name) || single_plot(name) || name == "marginsplot"
}

#[derive(Default)]
pub(super) struct Groups {
    ends: Vec<usize>,
    // A single parenthesized plot keeps its command and variables together.
    // Options before the closing parenthesis need an extra indentation level.
    inner_end: usize,
}

// Consume one parenthesized group, recording only its first outer comma.
// Quoted text and macro references are single tokens.
fn group<'a>(rest: &mut &'a [Token]) -> Option<(&'a [Token], Option<usize>)> {
    let mut depth = 0usize;
    let mut comma = None;
    for (i, token) in rest.iter().enumerate() {
        match token.kind {
            LeftParen | LeftBracket | LeftBrace => depth += 1,
            RightParen | RightBracket | RightBrace => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    let (group, tail) = rest.split_at(i + 1);
                    *rest = tail;
                    return Some((group, comma));
                }
            }
            Comma if depth == 1 && comma.is_none() => comma = Some(i),
            _ => {}
        }
    }
    None
}

// Only split literal option lists. Leave the full argument with its name,
// including any commas, quoted strings or nested options.
fn option<'a>(rest: &mut &'a [Token]) -> Option<(Span, &'a [Token])> {
    let name = rest.split_off_first().filter(|t| t.kind == Word)?;
    let mut span = name.span;
    let mut args = &[][..];
    if rest.first().is_some_and(|t| t.kind == LeftParen) {
        let (group, _) = group(rest)?;
        span.end = group.last()?.span.end;
        args = &group[1..group.len() - 1];
    }
    if rest.first().is_some_and(|t| t.span.start == span.end) {
        return None;
    }
    Some((span, args))
}

fn inner_options(mut rest: &[Token], parts: &mut Vec<Span>) -> Option<()> {
    while !rest.is_empty() {
        parts.push(option(&mut rest)?.0);
    }
    Some(())
}

// Consume the variable list and qualifiers as one unit. Commas inside an
// expression such as if inlist(group, 1, 2) do not start the option list.
fn single_body(source: &str, name: Span, rest: &mut &[Token]) -> Option<()> {
    let first = rest.first()?;
    if !single_plot(&source[name.start..name.end])
        || first.span.start == name.end
        || !matches!(first.kind, Word | LocalMacro | GlobalMacro)
    {
        return None;
    }
    while let Some(token) = rest.first() {
        match token.kind {
            Comma => break,
            LeftParen | LeftBracket => {
                group(rest)?;
            }
            LeftBrace | RightBrace | RightParen | RightBracket => return None,
            _ => *rest = &rest[1..],
        }
    }
    Some(())
}

pub(super) fn breaks(
    source: &str,
    code: &[Token],
    start: usize,
    head: Span,
    layout: &Layout<'_>,
) -> Option<Vec<(Span, usize)>> {
    let (parts, groups) = parts(source, code, start, head)?;
    if layout.options.wrap == WrapMode::Compact {
        return super::breaks(source, &parts, 0..0, layout);
    }
    structural_breaks(source, &parts, &groups, 0, layout)
}

pub(super) fn parts(
    source: &str,
    code: &[Token],
    start: usize,
    head: Span,
) -> Option<(Vec<Span>, Groups)> {
    let text = |span: Span| &source[span.start..span.end];
    if code.iter().any(|t| t.kind == Other && text(t.span) == "`") {
        return None;
    }
    let body: Vec<_> = code
        .iter()
        .copied()
        .filter(|t| t.span.start >= head.end && t.kind != Whitespace)
        .collect();
    let mut rest = body.as_slice();
    let name = if graph(text(head)) {
        rest.split_off_first()
            .filter(|t| t.kind == Word && twoway(text(t.span)))?
            .span
    } else {
        head
    };

    // The same safe parts serve both layouts. Structural mode also needs the
    // end of each layer and graph option so it can try them as complete rows.
    let mut parts = vec![Span {
        start,
        end: name.end,
    }];
    let mut groups = Groups {
        ends: vec![1],
        inner_end: 0,
    };
    let grouped = twoway(text(name)) && rest.first()?.kind == LeftParen;
    if !grouped && text(name) != "marginsplot" {
        let plot = if twoway(text(name)) {
            rest.split_off_first().filter(|t| t.kind == Word)?.span
        } else {
            name
        };
        single_body(source, plot, &mut rest)?;
    }
    while grouped && rest.first().is_some_and(|t| t.kind == LeftParen) {
        let (layer, comma) = group(&mut rest)?;
        if layer.get(1)?.kind != Word {
            return None;
        }
        let close = layer.len() - 1;
        let single = groups.ends.len() == 1 && !rest.first().is_some_and(|t| t.kind == LeftParen);
        let end = layer[comma.unwrap_or(close)].span.end;
        if single {
            single_body(source, layer[1].span, &mut &layer[2..close])?;
            parts[0].end = end;
        } else {
            parts.push(Span {
                start: layer[0].span.start,
                end,
            });
        }
        if let Some(i) = comma {
            if i + 1 == close {
                return None;
            }
            inner_options(&layer[i + 1..close], &mut parts)?;
            parts.last_mut()?.end = layer[close].span.end;
        }
        if single {
            groups.inner_end = parts.len();
            groups.ends.extend(2..=parts.len());
        } else {
            groups.ends.push(parts.len());
        }
    }
    let multilayer = grouped && groups.inner_end == 0;
    if !multilayer
        && body
            .iter()
            .any(|t| t.kind == Operator && source[t.span.start..].starts_with("||"))
    {
        return None;
    }
    if parts.len() == 1 && rest.is_empty() {
        return None;
    }
    if !rest.is_empty() {
        let comma = rest.split_off_first().filter(|t| t.kind == Comma)?;
        parts.last_mut()?.end = comma.span.end;
        if rest.is_empty() {
            return None;
        }
        while let Some(name) = rest.first() {
            let (span, args) = option(&mut rest)?;
            if multilayer && text(name.span) == "legend" && !args.is_empty() {
                let first = parts.len();
                inner_options(args, &mut parts)?;
                parts[first].start = span.start;
                parts.last_mut()?.end = span.end;
            } else {
                parts.push(span);
            }
            groups.ends.push(parts.len());
        }
    }
    if parts
        .windows(2)
        .any(|pair| !super::horizontal_space(&source[pair[0].end..pair[1].start]))
    {
        return None;
    }
    Some((parts, groups))
}

pub(super) fn structural_breaks(
    source: &str,
    parts: &[Span],
    groups: &Groups,
    offset: usize,
    layout: &Layout<'_>,
) -> Option<Vec<(Span, usize)>> {
    // A manually continued line may start or end in the middle of a group.
    let begin = groups.ends.partition_point(|&end| end <= offset);
    let starts_inside_group = offset > 0 && groups.ends[..begin].last() != Some(&offset);
    let mut gaps = Vec::new();
    let mut first = 0;
    for &end in &groups.ends[begin..] {
        let end = (end - offset).min(parts.len());
        let start = first;
        while first < end {
            let column = if first == 0 {
                0
            } else if first == start && first + offset >= groups.inner_end {
                layout.indent
            } else {
                layout.indent + layout.options.indent_width.get()
            };
            if first > 0 {
                gaps.push((
                    Span {
                        start: parts[first - 1].end,
                        end: parts[first].start,
                    },
                    column,
                ));
            }
            let next = super::row_end(source, parts, first..end, column, layout)?;
            // For long groups, break after the layer comma or the first
            // legend item before packing the remaining options.
            first = if first == start && next < end && (start > 0 || !starts_inside_group) {
                first + 1
            } else {
                next
            };
        }
        if first == parts.len() {
            break;
        }
    }
    Some(gaps)
}
