use std::{iter::Peekable, str::CharIndices};

use crate::{Delimiter, PrefixKind, Span, Token, TokenKind, token::DelimiterState};

#[derive(Clone, Copy, PartialEq, Eq)]
enum CommandState {
    Start,
    Prefix,
    Code,
    StarComment,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MacroKind {
    Local,
    Global,
}

fn starts_slash_comment(source: &str, start: usize) -> bool {
    source[start..].starts_with("//")
        && (start == 0 || source[..start].ends_with(char::is_whitespace))
}

fn is_name_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn skip_digits(chars: &mut Peekable<CharIndices<'_>>) {
    while chars.next_if(|&(_, c)| c.is_ascii_digit()).is_some() {}
}

fn lex_number(first: char, chars: &mut Peekable<CharIndices<'_>>) -> TokenKind {
    skip_digits(chars);
    let mut tail = chars.clone();
    let mut possible_factor = false;
    if first != '.' && tail.next_if(|&(_, c)| c == '.').is_some() {
        // A dot before a variable or macro may separate a factor level from its name.
        possible_factor = tail
            .peek()
            .is_some_and(|&(_, c)| is_name_start(c) || matches!(c, '`' | '$'));
        if !possible_factor {
            skip_digits(&mut tail);
            *chars = tail.clone();
        }
    }

    // Only commit an exponent, including its optional sign, once it has a digit.
    if tail.next_if(|&(_, c)| matches!(c, 'e' | 'E')).is_some() {
        let signed = tail.next_if(|&(_, c)| matches!(c, '+' | '-')).is_some();
        if tail.next_if(|&(_, c)| c.is_ascii_digit()).is_some() {
            skip_digits(&mut tail);
            // 2.e3 is a number, but 2.e3_score refers to a variable.
            if !possible_factor || signed || !tail.peek().is_some_and(|&(_, c)| is_name_char(c)) {
                *chars = tail;
            }
        }
    }
    TokenKind::Number
}

fn lex_missing_value(
    source: &str,
    start: usize,
    chars: &mut Peekable<CharIndices<'_>>,
) -> TokenKind {
    // A dot after a name, factor level, lag range, or macro is a separator.
    if source[..start].ends_with(|c| is_name_char(c) || matches!(c, '.' | ')' | ']' | '}' | '\'')) {
        return TokenKind::Other;
    }

    // Consume the optional letter only after ruling out a longer name.
    let mut tail = chars.clone();
    tail.next_if(|&(_, c)| c.is_ascii_lowercase());
    if tail
        .peek()
        .is_some_and(|&(_, c)| is_name_char(c) || matches!(c, '.' | '`' | '$'))
    {
        return TokenKind::Other;
    }
    *chars = tail;
    TokenKind::MissingValue
}

fn macro_escaped(source: &str, start: usize) -> bool {
    // Stata suppresses expansion only for a single preceding backslash.
    let prefix = &source[..start];
    prefix.ends_with('\\') && !prefix.ends_with("\\\\")
}

fn starts_global_macro(source: &str, start: usize) -> bool {
    !macro_escaped(source, start)
        && source[start + 1..].starts_with(|c| c == '{' || is_name_start(c))
}

fn lex_global_macro(
    source: &str,
    start: usize,
    chars: &mut Peekable<CharIndices<'_>>,
    references: Option<(MacroKind, &mut Vec<Token>)>,
) -> TokenKind {
    let (mut locals, globals) = match references {
        Some((MacroKind::Local, tokens)) => (Some(tokens), None),
        Some((MacroKind::Global, tokens)) => (None, Some(tokens)),
        None => (None, None),
    };
    let braced = chars.next_if(|&(_, c)| c == '{').is_some();
    while let Some(&(offset, c)) = chars.peek() {
        if is_name_char(c) {
            chars.next();
        } else if braced && c == '`' && starts_local_macro(source, offset) {
            chars.next();
            lex_local_macro(source, offset, chars, locals.as_deref_mut());
        } else {
            break;
        }
    }
    let kind = if braced && chars.next_if(|&(_, c)| c == '}').is_none() {
        TokenKind::UnterminatedGlobalMacro
    } else {
        TokenKind::GlobalMacro
    };
    if let Some(tokens) = globals {
        let end = chars.peek().map_or(source.len(), |&(offset, _)| offset);
        tokens.push(Token {
            kind,
            span: Span { start, end },
        });
    }
    kind
}

fn starts_local_macro(source: &str, start: usize) -> bool {
    // Compound quotes and inline expressions also start with a backtick.
    !macro_escaped(source, start)
        && source[start + 1..].starts_with(|c| is_name_char(c) || matches!(c, '*' | '`'))
}

fn lex_local_macro(
    source: &str,
    start: usize,
    chars: &mut Peekable<CharIndices<'_>>,
    mut references: Option<&mut Vec<Token>>,
) -> TokenKind {
    // Reserve slots on entry so nested references stay in source order.
    let mut open = Vec::new();
    let mut depth = 0;
    let mut opener = Some(start);
    loop {
        if let Some(start) = opener.take() {
            depth += 1;
            if let Some(tokens) = references.as_deref_mut() {
                open.push(tokens.len());
                tokens.push(Token {
                    kind: TokenKind::UnterminatedLocalMacro,
                    span: Span { start, end: start },
                });
            }
            chars.next_if(|&(_, c)| c == '*');
        }

        match chars.peek().copied() {
            Some((offset, '`')) if starts_local_macro(source, offset) => opener = Some(offset),
            Some((offset, '\'')) => {
                if let Some(tokens) = references.as_deref_mut() {
                    let token = &mut tokens[open.pop().unwrap()];
                    token.kind = TokenKind::LocalMacro;
                    token.span.end = offset + 1;
                }
                depth -= 1;
                if depth == 0 {
                    chars.next();
                    return TokenKind::LocalMacro;
                }
            }
            Some((_, c)) if is_name_char(c) => {}
            // Leave the first non-name character for the enclosing string or command.
            _ => {
                if let Some(tokens) = references {
                    let end = chars.peek().map_or(source.len(), |&(offset, _)| offset);
                    for index in open {
                        tokens[index].span.end = end;
                    }
                }
                return TokenKind::UnterminatedLocalMacro;
            }
        }
        chars.next();
    }
}

fn lex_string(
    source: &str,
    compound: bool,
    delimiter: Delimiter,
    chars: &mut Peekable<CharIndices<'_>>,
    mut references: Option<(MacroKind, &mut Vec<Token>)>,
) -> TokenKind {
    // Only paired delimiters change the nesting depth inside compound quotes.
    let mut depth = 1usize;
    while let Some((offset, ch)) =
        chars.next_if(|&(_, c)| delimiter == Delimiter::Semicolon || !matches!(c, '\r' | '\n'))
    {
        match (ch, &mut references) {
            ('`', _) if compound && chars.next_if(|&(_, c)| c == '"').is_some() => depth += 1,
            ('`', Some((MacroKind::Local, tokens))) if starts_local_macro(source, offset) => {
                lex_local_macro(source, offset, chars, Some(tokens));
            }
            ('$', Some((kind, tokens))) if starts_global_macro(source, offset) => {
                lex_global_macro(source, offset, chars, Some((*kind, tokens)));
            }
            ('"', _) if !compound || chars.next_if(|&(_, c)| c == '\'').is_some() => {
                depth -= 1;
                if depth == 0 {
                    return TokenKind::String;
                }
            }
            _ => {}
        }
    }
    TokenKind::UnterminatedString
}

/// Whether a star comment in newline mode also consumes the following line.
pub fn star_comment_continues(line: &str) -> bool {
    // The first unquoted // or /// determines whether the next line is part of this comment.
    let mut chars = line.char_indices().peekable();
    while let Some((offset, ch)) = chars.next() {
        match ch {
            '"' => {
                lex_string(line, false, Delimiter::Newline, &mut chars, None);
            }
            '`' if chars.next_if(|&(_, c)| c == '"').is_some() => {
                lex_string(line, true, Delimiter::Newline, &mut chars, None);
            }
            '/' if starts_slash_comment(line, offset) => {
                return line[offset..].starts_with("///");
            }
            _ => {}
        }
    }
    false
}

fn skip_semicolon_star_comment(source: &str, chars: &mut Peekable<CharIndices<'_>>) {
    // A star comments out one logical command. Leave its separator in the stream.
    while let Some((offset, ch)) = chars.next_if(|&(_, c)| c != ';') {
        match ch {
            '"' => {
                lex_string(source, false, Delimiter::Semicolon, chars, None);
            }
            '`' if chars.next_if(|&(_, c)| c == '"').is_some() => {
                lex_string(source, true, Delimiter::Semicolon, chars, None);
            }
            '/' if chars.next_if(|&(_, c)| c == '*').is_some() => {
                lex_block_comment(chars);
            }
            '/' if starts_slash_comment(source, offset) => skip_to_line_end(chars),
            _ => {}
        }
    }
}

fn skip_to_line_end(chars: &mut Peekable<CharIndices<'_>>) {
    while chars
        .peek()
        .is_some_and(|&(_, c)| !matches!(c, '\r' | '\n'))
    {
        chars.next();
    }
}

fn lex_block_comment(chars: &mut Peekable<CharIndices<'_>>) -> TokenKind {
    // The opening delimiter has already been consumed.
    let mut depth = 1usize;
    while let Some((_, ch)) = chars.next() {
        match ch {
            '/' if chars.next_if(|&(_, c)| c == '*').is_some() => depth += 1,
            '*' if chars.next_if(|&(_, c)| c == '/').is_some() => {
                depth -= 1;
                if depth == 0 {
                    return TokenKind::BlockComment;
                }
            }
            _ => {}
        }
    }
    TokenKind::UnterminatedBlockComment
}

fn lex_delimit(
    source: &str,
    start: usize,
    chars: &mut Peekable<CharIndices<'_>>,
    recover_reset: bool,
) -> Option<Delimiter> {
    let mut keyword = chars.clone();
    while keyword.next_if(|&(_, c)| is_name_char(c)).is_some() {}
    let name = &source[start + 1..keyword.peek()?.0];
    if name.is_empty() || !"delimit".starts_with(name) {
        return None;
    }

    // Look ahead without swallowing the whitespace, comments, or argument.
    let mut argument = keyword.clone();
    let delimiter = loop {
        match argument.next()?.1 {
            '\r' | '\n' => return None,
            c if c.is_whitespace() => {}
            '/' if argument.next_if(|&(_, c)| c == '*').is_some() => {
                lex_block_comment(&mut argument);
            }
            ';' if !recover_reset => break Delimiter::Semicolon,
            'c' if argument.next_if(|&(_, c)| c == 'r').is_some()
                && !argument.peek().is_some_and(|&(_, c)| is_name_char(c)) =>
            {
                break Delimiter::Newline;
            }
            _ => return None,
        }
    };
    if recover_reset {
        // A line beginning with a factor interaction can resemble an abbreviated reset.
        skip_boundary_trivia(source, Delimiter::Newline, &mut argument);
        if argument
            .peek()
            .is_some_and(|&(_, c)| !matches!(c, ';' | '\r' | '\n'))
        {
            return None;
        }
    }
    *chars = keyword;
    Some(delimiter)
}

// Only inspect the boundaries of Mata statements. Their contents never enter
// the Stata scanner, even when collecting macro references instead of tokens.
fn lex_mata(
    source: &str,
    delimiter: Delimiter,
    chars: &mut Peekable<CharIndices<'_>>,
) -> TokenKind {
    let mut opening = true;
    loop {
        let mut allow_colon = opening;
        let mut has_code = false;
        let mut close = None;
        while let Some((offset, ch)) = chars.next_if(|&(_, c)| match delimiter {
            Delimiter::Newline => !matches!(c, '\r' | '\n'),
            // The Stata delimiter controls the invocation. Inside the Mata
            // session, a new physical line can also introduce a standalone end.
            Delimiter::Semicolon => c != ';' && (opening || !matches!(c, '\r' | '\n')),
        }) {
            match ch {
                c if c.is_whitespace() => continue,
                ';' if close.is_some() => break,
                ':' if allow_colon => {
                    allow_colon = false;
                    continue;
                }
                '/' if chars.next_if(|&(_, c)| c == '*').is_some() => {
                    lex_block_comment(chars);
                    continue;
                }
                '/' if starts_slash_comment(source, offset) => {
                    skip_to_line_end(chars);
                    if source[offset..].starts_with("///") {
                        chars.next_if(|&(_, c)| c == '\r');
                        chars.next_if(|&(_, c)| c == '\n');
                    }
                    continue;
                }
                '"' => {
                    lex_string(source, false, delimiter, chars, None);
                }
                '`' if chars.next_if(|&(_, c)| c == '"').is_some() => {
                    lex_string(source, true, delimiter, chars, None);
                }
                _ => {}
            }

            // Save the position just after a possible closing keyword. Any
            // further code in the same statement disqualifies it.
            close = if !opening && !has_code && source[offset..].starts_with("end") {
                chars.nth(1);
                Some(chars.clone())
            } else {
                None
            };
            allow_colon = false;
            has_code = true;
        }
        if opening && has_code {
            return TokenKind::MataInline;
        }
        if let Some(after_end) = close {
            *chars = after_end;
            return TokenKind::MataBlock;
        }
        if chars.next().is_none() {
            return TokenKind::UnterminatedMataBlock;
        }
        opening = false;
    }
}

// Skip Stata comments around directive arguments and block boundaries.
fn skip_boundary_trivia(source: &str, delimiter: Delimiter, chars: &mut Peekable<CharIndices<'_>>) {
    while let Some(&(offset, ch)) = chars.peek() {
        match ch {
            '\r' | '\n' if delimiter == Delimiter::Newline => break,
            c if c.is_whitespace() => {
                chars.next();
            }
            '/' if source[offset..].starts_with("/*") => {
                let mut comment = chars.clone();
                comment.nth(1);
                if lex_block_comment(&mut comment) == TokenKind::UnterminatedBlockComment {
                    break;
                }
                *chars = comment;
            }
            '/' if starts_slash_comment(source, offset) => {
                skip_to_line_end(chars);
                if source[offset..].starts_with("///") {
                    chars.next_if(|&(_, c)| c == '\r');
                    chars.next_if(|&(_, c)| c == '\n');
                }
            }
            _ => break,
        }
    }
}

fn skip_python_string(
    source: &str,
    start: usize,
    quote: char,
    chars: &mut Peekable<CharIndices<'_>>,
) {
    let triple = if quote == '"' { "\"\"\"" } else { "'''" };
    let multiline = source[start..].starts_with(triple);
    if multiline {
        chars.nth(1);
    }
    while let Some((offset, ch)) = chars.next_if(|&(_, c)| multiline || !matches!(c, '\r' | '\n')) {
        if ch == '\\' {
            if let Some((_, '\r')) = chars.next() {
                chars.next_if(|&(_, c)| c == '\n');
            }
        } else if ch == quote {
            if !multiline {
                break;
            }
            if source[offset..].starts_with(triple) {
                chars.nth(1);
                break;
            }
        }
    }
}

fn skip_python_code(
    source: &str,
    chars: &mut Peekable<CharIndices<'_>>,
    is_separator: impl Fn(char) -> bool,
) {
    while let Some((offset, ch)) = chars.next_if(|&(_, c)| !is_separator(c)) {
        match ch {
            '#' => skip_to_line_end(chars),
            '\'' | '"' => skip_python_string(source, offset, ch, chars),
            _ => {}
        }
    }
}

// Leave comments and the command separator after a standalone end for Stata.
fn take_standalone_end(
    source: &str,
    chars: &mut Peekable<CharIndices<'_>>,
    is_separator: impl Fn(char) -> bool,
) -> bool {
    while chars.next_if(|&(_, c)| c.is_whitespace()).is_some() {}
    if let Some(&(offset, 'e')) = chars.peek()
        && source[offset..].starts_with("end")
    {
        let mut after = chars.clone();
        after.nth(2);
        let mut rest = after.clone();
        skip_boundary_trivia(source, Delimiter::Newline, &mut rest);
        if rest.peek().is_none_or(|&(_, c)| is_separator(c)) {
            *chars = after;
            return true;
        }
    }
    false
}

fn skip_input_data(source: &str, delimiter: Delimiter, chars: &mut Peekable<CharIndices<'_>>) {
    // Only physical row boundaries matter. Quotes, comments and command-like
    // text in an observation must never change the scanner state.
    let is_separator =
        |c| matches!(c, '\r' | '\n') || (delimiter == Delimiter::Semicolon && c == ';');
    while chars.peek().is_some() && !take_standalone_end(source, chars, is_separator) {
        skip_to_line_end(chars);
    }
}

fn lex_python(
    source: &str,
    delimiter: Delimiter,
    chars: &mut Peekable<CharIndices<'_>>,
) -> TokenKind {
    // Look ahead without consuming arguments of Stata commands like python script.
    let mut tail = chars.clone();
    skip_boundary_trivia(source, delimiter, &mut tail);
    let colon = tail.next_if(|&(_, c)| c == ':').is_some();
    if colon {
        skip_boundary_trivia(source, delimiter, &mut tail);
    }
    let semicolon = delimiter == Delimiter::Semicolon;
    let is_separator = |c| matches!(c, '\r' | '\n') || (semicolon && c == ';');
    if tail.peek().is_some_and(|&(_, c)| !is_separator(c)) {
        if !colon {
            return TokenKind::Word;
        }
        if semicolon {
            skip_python_code(source, &mut tail, |c| c == ';');
        } else {
            skip_to_line_end(&mut tail);
        }
        *chars = tail;
        return TokenKind::PythonInline;
    }

    *chars = tail;
    while chars.next().is_some() {
        if take_standalone_end(source, chars, is_separator) {
            return TokenKind::PythonBlock;
        }
        skip_python_code(source, chars, is_separator);
    }
    TokenKind::UnterminatedPythonBlock
}

pub fn lex(source: &str) -> Vec<Token> {
    scan(source, None, false)
}

/// Like [`lex`], but allow a standalone `#delimit cr` on a new line to
/// recover from a missing semicolon without losing later Stata commands.
pub fn lex_with_delimiter_recovery(source: &str) -> Vec<Token> {
    scan(source, None, true)
}

/// Locate opaque Mata invocations in source order. Each span starts at the
/// literal `mata` keyword and excludes any trailing Stata command terminator.
pub fn mata_regions(source: &str) -> Vec<Token> {
    lex(source)
        .into_iter()
        .filter(|t| t.kind.is_mata())
        .collect()
}

/// Locate embedded Python invocations in source order, excluding any trailing
/// Stata command terminator. Python management commands remain ordinary Stata.
pub fn python_regions(source: &str) -> Vec<Token> {
    lex(source)
        .into_iter()
        .filter(|t| t.kind.is_python())
        .collect()
}

/// Return all local references in source order, including nested references and
/// those in strings. Unlike `lex`, the resulting byte spans may overlap.
pub fn local_macros(source: &str) -> Vec<Token> {
    scan(source, Some(MacroKind::Local), false)
}

/// Return global references in source order, including those in strings.
/// Braced names may include local references. An unclosed name stops at
/// the first character outside the name or its embedded references.
pub fn global_macros(source: &str) -> Vec<Token> {
    scan(source, Some(MacroKind::Global), false)
}

fn scan(source: &str, query: Option<MacroKind>, recover_resets: bool) -> Vec<Token> {
    let mut chars = source.char_indices().peekable();
    let mut tokens = Vec::new();
    let mut command = CommandState::Start;
    let mut next_line = CommandState::Start;
    let mut boundaries = DelimiterState::default();
    let mut input_header = false;

    while let Some((start, ch)) = chars.next() {
        let delimiter = boundaries.mode;
        let references = query.map(|kind| (kind, &mut tokens));
        let kind = match ch {
            '\r' | '\n' => {
                if ch == '\r' && chars.peek().is_some_and(|&(_, c)| c == '\n') {
                    chars.next();
                }
                TokenKind::Newline
            }
            _ if command == CommandState::StarComment
                || (ch == '*' && command == CommandState::Start) =>
            {
                if delimiter == Delimiter::Semicolon {
                    skip_semicolon_star_comment(source, &mut chars);
                } else {
                    skip_to_line_end(&mut chars);
                }
                TokenKind::StarComment
            }
            '/' if chars.next_if(|&(_, c)| c == '*').is_some() => lex_block_comment(&mut chars),
            '/' if starts_slash_comment(source, start)
                || (delimiter == Delimiter::Semicolon
                    && command == CommandState::Start
                    && source[start..].starts_with("//")) =>
            {
                skip_to_line_end(&mut chars);
                if source[start..].starts_with("///") {
                    TokenKind::ContinuationComment
                } else {
                    TokenKind::SlashComment
                }
            }
            '"' => lex_string(source, false, delimiter, &mut chars, references),
            '`' if chars.next_if(|&(_, c)| c == '"').is_some() => {
                lex_string(source, true, delimiter, &mut chars, references)
            }
            '`' if starts_local_macro(source, start) => lex_local_macro(
                source,
                start,
                &mut chars,
                (query == Some(MacroKind::Local)).then_some(&mut tokens),
            ),
            '$' if starts_global_macro(source, start) => {
                lex_global_macro(source, start, &mut chars, references)
            }
            c if c.is_whitespace() => {
                while chars
                    .peek()
                    .is_some_and(|&(_, c)| c.is_whitespace() && !matches!(c, '\r' | '\n'))
                {
                    chars.next();
                }
                TokenKind::Whitespace
            }
            c if is_name_start(c) => {
                while chars.next_if(|&(_, c)| is_name_char(c)).is_some() {}
                let end = chars.peek().map_or(source.len(), |&(offset, _)| offset);
                if matches!(command, CommandState::Start | CommandState::Prefix)
                    && !source[end..].starts_with(['`', '$'])
                {
                    match &source[start..end] {
                        "inp" | "inpu" | "input" => {
                            input_header = true;
                            TokenKind::Word
                        }
                        "mata" => lex_mata(source, delimiter, &mut chars),
                        "python" => lex_python(source, delimiter, &mut chars),
                        _ => TokenKind::Word,
                    }
                } else {
                    TokenKind::Word
                }
            }
            '0'..='9' => lex_number(ch, &mut chars),
            '.' if chars.peek().is_some_and(|&(_, c)| c.is_ascii_digit()) => {
                lex_number(ch, &mut chars)
            }
            '.' => lex_missing_value(source, start, &mut chars),
            '+' | '-' | '*' | '/' | '^' | '&' | '|' => TokenKind::Operator,
            '=' | '<' | '>' | '!' | '~' => {
                chars.next_if(|&(_, c)| c == '=');
                TokenKind::Operator
            }
            '#' => {
                let at_start = command == CommandState::Start;
                let recover_reset = !at_start
                    && recover_resets
                    && delimiter == Delimiter::Semicolon
                    && tokens
                        .iter()
                        .rev()
                        .find(|t| {
                            !matches!(t.kind, TokenKind::Whitespace | TokenKind::BlockComment)
                        })
                        .is_some_and(|t| t.kind == TokenKind::Newline);
                if (at_start || recover_reset)
                    && let Some(mode) = lex_delimit(source, start, &mut chars, recover_reset)
                {
                    TokenKind::Delimit(mode)
                } else {
                    chars.next_if(|&(_, c)| c == '#');
                    TokenKind::Operator
                }
            }
            '(' => TokenKind::LeftParen,
            ')' => TokenKind::RightParen,
            '[' => TokenKind::LeftBracket,
            ']' => TokenKind::RightBracket,
            '{' => TokenKind::LeftBrace,
            '}' => TokenKind::RightBrace,
            ',' => TokenKind::Comma,
            ':' => TokenKind::Colon,
            ';' => TokenKind::Semicolon,
            _ => TokenKind::Other,
        };

        let end = chars.peek().map_or(source.len(), |&(offset, _)| offset);
        let ends_command = boundaries.advance(kind);
        match kind {
            _ if ends_command => {
                command = next_line;
                next_line = CommandState::Start;
            }
            TokenKind::StarComment => {
                if delimiter == Delimiter::Newline && star_comment_continues(&source[start..end]) {
                    next_line = CommandState::StarComment;
                }
            }
            TokenKind::Newline
            | TokenKind::ContinuationComment
            | TokenKind::Whitespace
            | TokenKind::BlockComment
            | TokenKind::SlashComment => {}
            TokenKind::Word
                if matches!(command, CommandState::Start | CommandState::Prefix)
                    && matches!(
                        PrefixKind::from_word(&source[start..end]),
                        Some(PrefixKind::Capture | PrefixKind::Quietly | PrefixKind::Noisily)
                    ) =>
            {
                command = CommandState::Prefix;
            }
            TokenKind::Colon if command == CommandState::Prefix => {}
            _ => command = CommandState::Code,
        }
        if query.is_none() {
            tokens.push(Token {
                kind,
                span: Span { start, end },
            });
        }
        // The header itself can span several lines, so wait for its logical end.
        if input_header && ends_command {
            input_header = false;
            let start = end;
            skip_input_data(source, delimiter, &mut chars);
            let end = chars.peek().map_or(source.len(), |&(offset, _)| offset);
            if query.is_none() && start < end {
                tokens.push(Token {
                    kind: TokenKind::InputData,
                    span: Span { start, end },
                });
            }
        }
    }

    tokens
}
