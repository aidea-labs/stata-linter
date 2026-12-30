use super::{Layout, horizontal_space, plots};
use stata_lint::WrapMode;
use stata_syntax::{Span, Token, TokenKind, commands_from_tokens, lex};

// Discover safe boundaries across the whole command. Mask only lexer-identified
// continuations and newlines, keeping byte offsets valid even for UTF-8 comments.
// All width calculations and edits below use the original physical lines.
fn logical_text(source: &str, code: &[Token], span: Span) -> String {
    let mut text = String::with_capacity(span.end - span.start);
    let mut cursor = span.start;
    for token in code {
        if matches!(
            token.kind,
            TokenKind::Newline | TokenKind::ContinuationComment
        ) {
            text.push_str(&source[cursor..token.span.start]);
            text.extend(std::iter::repeat_n(' ', token.span.end - token.span.start));
            cursor = token.span.end;
        }
    }
    text.push_str(&source[cursor..span.end]);
    text
}

pub(super) fn breaks(
    source: &str,
    code: &[Token],
    start: usize,
    plot: bool,
    terminator: Option<Span>,
    layout: &Layout<'_>,
    long: impl Iterator<Item = usize>,
) -> Option<Vec<(Span, usize)>> {
    let end = code.last()?.span.end;
    let text = logical_text(source, code, Span { start, end });
    let tokens = lex(&text);
    let commands = commands_from_tokens(&tokens);
    let [command] = commands.as_slice() else {
        return None;
    };
    let head = command.head(&text, &tokens)?.name;
    let (mut parts, qualifiers, groups) = if plot {
        let (parts, groups) = plots::parts(&text, &tokens, 0, head)?;
        (parts, 0..0, groups)
    } else {
        let (parts, qualifiers) = super::parts(&text, &tokens, command, 0, head)?;
        (parts, qualifiers, plots::Groups::default())
    };
    for part in &mut parts {
        part.start += start;
        part.end += start;
    }

    let mut gaps = Vec::new();
    let mut long = long.peekable();
    let mut line_start = start;
    let lines = code
        .iter()
        .filter(|t| t.kind == TokenKind::Newline)
        .map(|t| t.span)
        .chain([Span { start: end, end }]);
    for newline in lines {
        let left = line_start;
        let right = newline.start;
        line_start = newline.end;
        let suffix = terminator
            .filter(|gap| gap.start == right && horizontal_space(&source[gap.start..gap.end]));
        if long
            .next_if(|&offset| offset < suffix.map_or(right, |gap| gap.end + 1))
            .is_none()
        {
            continue;
        }
        // Clip the first and last piece to this line. This includes its current
        // indentation and any original "/// explanation" in the width budget.
        let first = parts.partition_point(|p| p.end <= left);
        let last = parts.partition_point(|p| p.start < right);
        if first >= last {
            continue;
        }
        let mut row = parts[first..last].to_vec();
        row[0].start = left;
        row.last_mut()?.end = right;
        let planned = if plot && layout.options.wrap == WrapMode::Structural {
            plots::structural_breaks(source, &row, &groups, first, layout)
        } else {
            let clip = |index: usize| index.clamp(first, last) - first;
            super::breaks(
                source,
                &row,
                clip(qualifiers.start)..clip(qualifiers.end),
                layout,
            )
        };
        // An indivisible item may leave this line long without preventing a
        // different line of the same command from being wrapped.
        if let Some(planned) = planned
            && planned
                .iter()
                .all(|(gap, _)| horizontal_space(&source[gap.start..gap.end]))
        {
            gaps.extend(planned);
            if let Some(gap) = suffix {
                gaps.push((gap, layout.indent - layout.options.indent_width.get()));
            }
        }
    }
    Some(gaps)
}
