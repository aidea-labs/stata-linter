use std::ops::Range;

use crate::{Span, Token, TokenKind, abbreviations, lex, token::DelimiterState};

/// A logical command from its first through its last code token.
/// Both ranges are half-open and retain any intervening comments and whitespace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// Byte offsets in the original UTF-8 source.
    pub span: Span,
    /// Indices in the token stream returned by [`lex`].
    pub token_range: Range<usize>,
}

/// The literal command name and its prefixes, in source order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandHead {
    /// Byte range of the name as written, without expanding abbreviations.
    pub name: Span,
    pub prefixes: Vec<CommandPrefix>,
}

/// The main command's option list, using half-open UTF-8 byte ranges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOptions {
    /// The outer comma that introduces the list.
    pub comma: Span,
    /// From the comma through the last code token, excluding the terminator.
    pub span: Span,
    /// Literal options in source order, including repetitions.
    pub items: Vec<CommandOption>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandOption {
    /// The option name as written.
    pub name: Span,
    /// The text inside the outer parentheses, if present.
    pub argument: Option<Span>,
    /// The name through the closing parenthesis, or just the name for a flag.
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandPrefix {
    pub kind: PrefixKind,
    /// Just the prefix keyword, including its original spelling.
    pub name: Span,
    /// The whole prefix, including any grouping variables, options and colon.
    pub span: Span,
}

/// Command prefix recognized by the Stata command parser.
///
/// Since 0.2, the public enum also represents the `simulate` prefix.
/// Exhaustive matches written for 0.1 must handle `Simulate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefixKind {
    Quietly,
    Noisily,
    Capture,
    By,
    Bysort,
    /// Monte Carlo simulation with a statistic list and options before the colon.
    Simulate,
}

impl PrefixKind {
    pub(crate) fn from_word(word: &str) -> Option<Self> {
        match word {
            "by" => Some(Self::By),
            // Stata accepts this exact alias but rejects simula and simulat.
            "simul" | "simulate" => Some(Self::Simulate),
            _ if word.len() >= 3 && "bysort".starts_with(word) => Some(Self::Bysort),
            _ if word.len() >= 3 && "quietly".starts_with(word) => Some(Self::Quietly),
            _ if word.len() >= 3 && "capture".starts_with(word) => Some(Self::Capture),
            _ if "noisily".starts_with(word) => Some(Self::Noisily),
            _ => None,
        }
    }
}

impl Command {
    pub(crate) fn code(
        &self,
        tokens: &[Token],
    ) -> Option<impl DoubleEndedIterator<Item = Token> + Clone> {
        Some(
            tokens
                .get(self.token_range.clone())?
                .iter()
                .copied()
                .filter(|token| !is_trivia(token.kind)),
        )
    }

    /// Locate the main command and its prefixes using the original source and
    /// full token stream from [`lex`]. No list of known commands is required.
    /// Directives, block delimiters, incomplete prefixes and macro-generated
    /// names have no statically identifiable command name.
    pub fn head(&self, source: &str, tokens: &[Token]) -> Option<CommandHead> {
        self.head_with_programs(source, tokens, |_| false)
    }

    /// Like [`Self::head`], but stop at a known program name before consuming
    /// it as a prefix. The predicate receives literal, unexpanded spellings.
    pub fn head_with_programs(
        &self,
        source: &str,
        tokens: &[Token],
        is_program: impl Fn(&str) -> bool,
    ) -> Option<CommandHead> {
        let mut code = self.code(tokens)?.peekable();
        let mut prefixes = Vec::new();
        loop {
            let token = code.next()?;
            let name = token.span;
            if let Some(keyword) = token.kind.embedded_keyword() {
                // Only the invocation keyword belongs to Stata's command syntax.
                return Some(CommandHead {
                    name: Span {
                        start: name.start,
                        end: name.start + keyword.len(),
                    },
                    prefixes,
                });
            }
            if token.kind != TokenKind::Word {
                return None;
            }
            // An adjacent macro can change the name or turn a prefix into a command.
            if code
                .peek()
                .is_some_and(|next| next.span.start == name.end && is_macro(next.kind))
            {
                return None;
            }
            let word = source.get(name.start..name.end)?;
            if is_program(word) {
                return Some(CommandHead { name, prefixes });
            }
            let Some(kind) = PrefixKind::from_word(word) else {
                return Some(CommandHead { name, prefixes });
            };
            let end = match kind {
                PrefixKind::Simulate => simulate_prefix_end(source, &mut code)?,
                PrefixKind::By | PrefixKind::Bysort => {
                    let (index, colon) = outer_tokens(&mut code)
                        .enumerate()
                        .find(|(_, token)| token.kind == TokenKind::Colon)?;
                    (index != 0).then_some(colon.span.end)?
                }
                PrefixKind::Quietly | PrefixKind::Noisily | PrefixKind::Capture => code
                    .next_if(|next| next.kind == TokenKind::Colon)
                    .map_or(name.end, |colon| colon.span.end),
            };
            prefixes.push(CommandPrefix {
                kind,
                name,
                span: Span {
                    start: name.start,
                    end,
                },
            });
        }
    }

    /// The text stored by a direct `local` or `global` definition, excluding
    /// the macro name. Evaluated expressions and extended functions are code.
    pub fn macro_text(&self, source: &str, tokens: &[Token]) -> Option<Span> {
        use TokenKind::*;

        let command = self.head(source, tokens)?.name;
        if !is_macro_definition(source.get(command.start..command.end)?) {
            return None;
        }
        let mut tail = self
            .code(tokens)?
            .filter(|t| t.span.start >= command.end && t.kind != Semicolon)
            .peekable();
        // A name such as part`i' can span several adjacent tokens.
        let name_part = |t: &Token| matches!(t.kind, Word | Number | LocalMacro | GlobalMacro);
        let mut name = tail.next().filter(name_part)?;
        while let Some(part) = tail.next_if(|t| t.span.start == name.span.end && name_part(t)) {
            name = part;
        }
        let first = tail.next()?;
        if first.kind == Colon || source.get(first.span.start..first.span.end)? == "=" {
            return None;
        }
        Some(Span {
            start: first.span.start,
            end: tail.next_back().unwrap_or(first).span.end,
        })
    }

    /// The main command's arguments as one half-open UTF-8 byte range.
    /// Keep the text between the first and last argument tokens verbatim,
    /// stopping before outer qualifiers, options or the command terminator.
    pub fn arguments(&self, source: &str, tokens: &[Token]) -> Option<Span> {
        let name = self.head(source, tokens)?.name;
        let command = source.get(name.start..name.end)?;
        let mut tail = self
            .code(tokens)?
            .skip_while(|t| t.span.start < name.end)
            .peekable();
        let allows_qualifiers = accepts_sample_qualifiers(command);
        if allows_qualifiers && let Some(end) = plot_arguments_end(source, tail.clone()) {
            return Some(Span {
                start: tail.next()?.span.start,
                end,
            });
        }
        let mut arguments = None;
        let mut previous = None;
        while let Some(token) = tail.next() {
            let last = match token.kind {
                TokenKind::Comma | TokenKind::Semicolon => break,
                TokenKind::Word
                    if allows_qualifiers && is_literal_word(previous, token, tail.peek()) =>
                {
                    if matches!(source.get(token.span.start..token.span.end)?, "if" | "in")
                        && !follows_assignment(source, previous)
                    {
                        break;
                    }
                    token
                }
                TokenKind::LeftBracket
                    if allows_qualifiers && starts_weight(source, tail.clone()) =>
                {
                    break;
                }
                // Skip a complete group so its commas and keywords stay in the arguments.
                TokenKind::LeftParen | TokenKind::LeftBracket | TokenKind::LeftBrace => {
                    outer_tokens(std::iter::once(token).chain(&mut tail)).nth(1)?
                }
                _ => token,
            };
            arguments.get_or_insert(token.span).end = last.span.end;
            previous = Some(last);
        }
        arguments
    }

    // Sample and weight qualifiers share command and plot boundaries.
    fn sample_tokens(
        &self,
        source: &str,
        tokens: &[Token],
    ) -> Option<impl Iterator<Item = Token> + Clone> {
        let name = self.head(source, tokens)?.name;
        let command = source.get(name.start..name.end)?;
        if !accepts_sample_qualifiers(command) {
            return None;
        }
        let code = self.code(tokens)?;
        let tail = code.clone().skip_while(|t| t.span.start < name.end);
        let start = plot_arguments_end(source, tail).unwrap_or(name.end);
        Some(code.skip_while(move |t| t.span.start < start))
    }

    /// Return the main command's sample restriction, from the literal `if`
    /// through the last expression token. Internal trivia stays in the span.
    /// Neither programming conditions nor individual plot restrictions apply.
    pub fn if_qualifier(&self, source: &str, tokens: &[Token]) -> Option<Span> {
        let mut tail = self.sample_tokens(source, tokens)?.peekable();
        let mut start = None;
        let mut end = None;
        let mut previous = None;
        while let Some(token) = tail.next() {
            let before = previous.replace(token);
            match token.kind {
                TokenKind::Comma | TokenKind::Semicolon => break,
                TokenKind::Operator if is_pipe(source, token) => break,
                TokenKind::LeftParen | TokenKind::LeftBracket | TokenKind::LeftBrace => {
                    if token.kind == TokenKind::LeftBracket
                        && start.is_some()
                        && starts_weight(source, tail.clone())
                    {
                        break;
                    }
                    let group = std::iter::once(token).chain(&mut tail);
                    end = Some(outer_tokens(group).nth(1)?.span.end);
                    continue;
                }
                TokenKind::Word if is_literal_word(before, token, tail.peek()) => {
                    match source.get(token.span.start..token.span.end)? {
                        "if" if !follows_assignment(source, before) => {
                            if start.replace(token.span.start).is_some() {
                                return None;
                            }
                            end = None;
                            continue;
                        }
                        "in" | "using" if start.is_some() => break,
                        _ => {}
                    }
                }
                _ => {}
            }
            end = Some(token.span.end);
        }
        Some(Span {
            start: start?,
            end: end?,
        })
    }

    /// Return the main command's observation range from `in` through its last
    /// endpoint, preserving macro references without expanding them.
    pub fn in_qualifier(&self, source: &str, tokens: &[Token]) -> Option<Span> {
        let mut code = outer_tokens(self.sample_tokens(source, tokens)?)
            .take_while(|t| t.kind != TokenKind::Comma && !is_pipe(source, *t))
            .peekable();
        let mut previous = None;
        let mut range = None;
        while let Some(token) = code.next() {
            let before = previous.replace(token);
            if !is_literal_word(before, token, code.peek())
                || source.get(token.span.start..token.span.end)? != "in"
                || follows_assignment(source, before)
            {
                continue;
            }
            if range.is_some() {
                return None;
            }
            let mut end = observation_end(source, &mut code)?;
            if code
                .next_if(|t| source.get(t.span.start..t.span.end) == Some("/"))
                .is_some()
            {
                end = observation_end(source, &mut code)?;
            }
            // Don't accept just the valid prefix of a malformed range.
            if let Some(next) = code.peek()
                && next.kind != TokenKind::LeftBracket
                && !matches!(source.get(next.span.start..next.span.end)?, "if" | "using")
            {
                return None;
            }
            range = Some(Span {
                start: token.span.start,
                end,
            });
        }
        range
    }

    /// Return the main command's literal weight qualifier, including both
    /// brackets and all original text between them. Macros are not expanded.
    pub fn weight_qualifier(&self, source: &str, tokens: &[Token]) -> Option<Span> {
        let mut tail = self.sample_tokens(source, tokens)?.peekable();
        let mut weight = None;
        while let Some(token) = tail.next() {
            match token.kind {
                TokenKind::Comma | TokenKind::Semicolon => break,
                TokenKind::Operator if is_pipe(source, token) => break,
                TokenKind::LeftBracket
                    if starts_weight(source, tail.clone())
                        && is_weight_type(source, tail.peek()?.span) =>
                {
                    if weight.is_some() {
                        return None;
                    }
                    tail.nth(1)?; // Consume the type and assignment operator.
                    weight = Some(Span {
                        start: token.span.start,
                        end: weight_expression_end(&mut tail)?,
                    });
                }
                TokenKind::LeftParen | TokenKind::LeftBracket | TokenKind::LeftBrace => {
                    outer_tokens(std::iter::once(token).chain(&mut tail)).nth(1)?;
                }
                _ => {}
            }
        }
        weight
    }

    /// Locate the outer comma and literal options after the main command name.
    /// In pipe-separated twoway plots, only an explicit `||,` introduces a
    /// distinct graph option list. No macros or abbreviations are expanded.
    pub fn options(&self, source: &str, tokens: &[Token]) -> Option<CommandOptions> {
        let name = self.head(source, tokens)?.name;
        let mut tail = self
            .code(tokens)?
            .skip_while(|t| t.span.start < name.end)
            .peekable();
        let command = source.get(name.start..name.end)?;
        if matches!(abbreviations::command(command), "twoway" | "graph")
            && let Some(pipe) = last_pipe(source, tail.clone())
        {
            tail.find(|t| t.span.start == pipe.span.end)?;
            if tail.peek()?.kind != TokenKind::Comma {
                return None;
            }
        }
        let mut code = outer_tokens(tail).peekable();
        let comma = code.find(|token| token.kind == TokenKind::Comma)?.span;
        let mut span = comma;
        let mut items = Vec::new();
        let mut previous = None;
        while let Some(token) = code.next() {
            span.end = token.span.end;
            if !is_literal_word(previous.replace(token), token, code.peek()) {
                continue;
            }
            let name = token.span;
            let argument = if let Some(open) = code.next_if(|t| t.kind == TokenKind::LeftParen) {
                let close = code.next_if(|t| t.kind == TokenKind::RightParen)?;
                span.end = close.span.end;
                Some(Span {
                    start: open.span.end,
                    end: close.span.start,
                })
            } else {
                None
            };
            items.push(CommandOption {
                name,
                argument,
                span: Span {
                    start: name.start,
                    end: span.end,
                },
            });
        }
        Some(CommandOptions { comma, span, items })
    }
}

fn accepts_sample_qualifiers(command: &str) -> bool {
    !matches!(
        abbreviations::command(command),
        "if" | "else" | "while" | "for" | "foreach" | "forvalues" | "local" | "global"
    )
}

pub(crate) fn is_macro_definition(command: &str) -> bool {
    matches!(abbreviations::command(command), "local" | "global")
}

fn follows_assignment(source: &str, previous: Option<Token>) -> bool {
    previous.is_some_and(|t| source.get(t.span.start..t.span.end) == Some("="))
}

fn observation_end(source: &str, code: &mut impl Iterator<Item = Token>) -> Option<usize> {
    let mut token = code.next()?;
    match source.get(token.span.start..token.span.end)? {
        "f" | "F" | "l" | "L" => return Some(token.span.end),
        "-" => token = code.next()?,
        _ => {}
    }
    let text = source.get(token.span.start..token.span.end)?;
    let complete = match token.kind {
        TokenKind::Number => text.bytes().all(|b| b.is_ascii_digit()),
        TokenKind::LocalMacro => true,
        // A closing brace can hide an unterminated local in a global name.
        TokenKind::GlobalMacro => {
            !text.contains('`')
                || crate::local_macros(text)
                    .iter()
                    .all(|part| part.kind == TokenKind::LocalMacro)
        }
        _ => false,
    };
    complete.then_some(token.span.end)
}

// The lexer emits two separate operators for a plot separator.
fn is_pipe(source: &str, token: Token) -> bool {
    token.kind == TokenKind::Operator && source.get(token.span.start..=token.span.end) == Some("||")
}

fn last_pipe(source: &str, code: impl Iterator<Item = Token>) -> Option<Token> {
    outer_tokens(code).filter(|t| is_pipe(source, *t)).last()
}

// Plot-level qualifiers and options belong to the arguments of the graph.
// A final `|| if`, `|| in` or `||,` introduces the graph's own clauses.
fn plot_arguments_end(
    source: &str,
    mut tail: impl Iterator<Item = Token> + Clone,
) -> Option<usize> {
    let pipe = last_pipe(source, tail.clone())?;
    let end = tail.find(|t| t.span.start == pipe.span.end)?.span.end;
    let Some(first) = tail.clone().next() else {
        return Some(end);
    };
    if matches!(first.kind, TokenKind::Comma | TokenKind::Semicolon)
        || matches!(source.get(first.span.start..first.span.end)?, "if" | "in")
    {
        return Some(end);
    }
    // A model equation (`|| id:`) leaves the sample in the first equation.
    if outer_tokens(tail.clone()).any(|t| t.kind == TokenKind::Colon) {
        return None;
    }
    Some(
        tail.take_while(|t| t.kind != TokenKind::Semicolon)
            .last()?
            .span
            .end,
    )
}

// A subscript may contain comparisons, but only a weight starts with name =.
fn starts_weight(source: &str, mut body: impl Iterator<Item = Token>) -> bool {
    body.next()
        .is_some_and(|t| t.kind == TokenKind::Word || is_macro(t.kind))
        && body.next().is_some_and(|t| {
            t.kind == TokenKind::Operator && source.get(t.span.start..t.span.end) == Some("=")
        })
}

fn is_weight_type(source: &str, name: Span) -> bool {
    source.get(name.start..name.end).is_some_and(|word| {
        word.len() >= 2
            && ["aweight", "fweight", "iweight", "pweight"]
                .iter()
                .any(|full| full.starts_with(word))
    })
}

// Match the outer ']' only after all subscripts and function calls have closed.
fn weight_expression_end(body: &mut impl Iterator<Item = Token>) -> Option<usize> {
    use TokenKind::*;

    let mut closers = Vec::new();
    let mut has_operand = false;
    for token in body {
        match token.kind {
            RightBracket if closers.is_empty() => return has_operand.then_some(token.span.end),
            LeftParen => closers.push(RightParen),
            LeftBracket => closers.push(RightBracket),
            LeftBrace => closers.push(RightBrace),
            RightParen | RightBracket | RightBrace => {
                if closers.pop()? != token.kind {
                    return None;
                }
            }
            Comma if closers.is_empty() => return None,
            Semicolon | UnterminatedString | UnterminatedLocalMacro | UnterminatedGlobalMacro => {
                return None;
            }
            Word | Number | MissingValue | String | LocalMacro | GlobalMacro => has_operand = true,
            _ => {}
        }
    }
    None
}

fn is_literal_word(before: Option<Token>, token: Token, after: Option<&Token>) -> bool {
    token.kind == TokenKind::Word
        && !before.is_some_and(|t| t.span.end == token.span.start && is_macro(t.kind))
        && !after.is_some_and(|t| t.span.start == token.span.end && is_macro(t.kind))
}

fn is_macro(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::LocalMacro
            | TokenKind::GlobalMacro
            | TokenKind::UnterminatedLocalMacro
            | TokenKind::UnterminatedGlobalMacro
    )
}

// In addition to opaque lexical macro names, a simulate statistic may contain
// an unevaluated inline macro expression or extended function. Its opening
// backtick and closing apostrophe are separate tokens in the current lexer.
// Do not confuse a colon inside that expression with the prefix separator.
fn simulate_prefix_end(source: &str, code: &mut impl Iterator<Item = Token>) -> Option<usize> {
    use TokenKind::*;

    let mut groups = Vec::new();
    let mut expansions = 0usize;
    let mut has_header = false;
    for token in code {
        if matches!(
            token.kind,
            Semicolon | UnterminatedString | UnterminatedGlobalMacro
        ) {
            return None;
        }
        let text = source.get(token.span.start..token.span.end)?;
        let rest = source.get(token.span.end..)?;
        // The lexer deliberately stops at computed-name fragments. Only
        // resume a fragment at a recognized continuation, and require every
        // opened reference to close before considering a prefix separator.
        if token.kind == UnterminatedLocalMacro {
            let function = text
                .rsplit_once('`')
                .is_some_and(|(_, name)| matches!(name, "macval" | "r" | "e" | "s" | "c"));
            if !((function && rest.starts_with('('))
                || rest.starts_with('$')
                || ["`=", "`:", "`++", "`--", "++'", "--'"]
                    .iter()
                    .any(|prefix| rest.starts_with(prefix)))
            {
                return None;
            }
            let opened = text.bytes().filter(|&b| b == b'`').count();
            let closed = text.bytes().filter(|&b| b == b'\'').count();
            expansions += opened.checked_sub(closed)?;
            has_header = true;
            continue;
        }
        if text == "`"
            && [":", "=", "++", "--"]
                .iter()
                .any(|prefix| rest.starts_with(prefix))
        {
            expansions += 1;
            has_header = true;
            continue;
        }
        if expansions != 0 {
            if text == "'" {
                expansions -= 1;
            }
            continue;
        }
        match token.kind {
            LeftParen => groups.push(RightParen),
            LeftBracket => groups.push(RightBracket),
            LeftBrace => groups.push(RightBrace),
            RightParen | RightBracket | RightBrace => {
                if groups.pop()? != token.kind {
                    return None;
                }
            }
            Colon if groups.is_empty() => return has_header.then_some(token.span.end),
            _ => {}
        }
        has_header = true;
    }
    None
}

// Keep the two endpoints of each outer group, hiding everything inside it.
// Strings, comments and macro references have already been handled by the lexer.
fn outer_tokens(mut code: impl Iterator<Item = Token>) -> impl Iterator<Item = Token> {
    let mut depth = 0usize;
    std::iter::from_fn(move || {
        for token in &mut code {
            let outer = depth == 0;
            match token.kind {
                TokenKind::LeftParen | TokenKind::LeftBracket | TokenKind::LeftBrace => depth += 1,
                TokenKind::RightParen | TokenKind::RightBracket | TokenKind::RightBrace => {
                    depth = depth.checked_sub(1)?;
                }
                TokenKind::Semicolon => return None,
                _ => {}
            }
            if outer || depth == 0 {
                return Some(token);
            }
        }
        None
    })
    .fuse()
}

fn is_trivia(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Newline
            | TokenKind::InputData
            | TokenKind::ContinuationComment
            | TokenKind::Whitespace
            | TokenKind::StarComment
            | TokenKind::SlashComment
            | TokenKind::BlockComment
            | TokenKind::UnterminatedBlockComment
    )
}

/// Group commands, retaining each `#delimit` directive as its own command.
/// In semicolon mode, the terminating semicolon belongs to the command.
pub fn commands(source: &str) -> Vec<Command> {
    commands_from_tokens(&lex(source))
}

/// Like [`commands`], using an existing token stream from [`lex`].
pub fn commands_from_tokens(tokens: &[Token]) -> Vec<Command> {
    let mut commands = Vec::new();
    let mut current: Option<Command> = None;
    let mut delimiter = DelimiterState::default();

    for (index, token) in tokens.iter().enumerate() {
        // A recovered reset starts a new command even after a missing ';'.
        if matches!(token.kind, TokenKind::Delimit(_)) {
            commands.extend(current.take());
        }
        let ends_command = delimiter.advance(token.kind);
        if !is_trivia(token.kind) {
            if let Some(command) = &mut current {
                command.span.end = token.span.end;
                command.token_range.end = index + 1;
            } else if !ends_command {
                current = Some(Command {
                    span: token.span,
                    token_range: index..index + 1,
                });
            }
        }
        if ends_command {
            commands.extend(current.take());
        }
    }
    commands.extend(current);
    commands
}
