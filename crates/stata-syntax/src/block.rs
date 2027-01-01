use std::ops::Range;

use crate::{
    Command, Span, Token, TokenKind, abbreviations, command::is_macro_definition,
    commands_from_tokens, lex,
};

/// A block in the logical command stream, including its opening command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BraceBlock {
    /// Byte span of the opening brace alone.
    pub open: Span,
    /// Byte span of the closing brace, or `None` if still open at EOF.
    pub close: Option<Span>,
    /// Half-open command indices, including the closing command when present.
    pub command_range: Range<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BraceBlocks {
    /// Blocks in opening order, including unclosed blocks.
    pub blocks: Vec<BraceBlock>,
    /// Zero-based depth for every logical command, including directives.
    /// A header and its closing brace share the depth of the enclosing scope.
    pub command_depths: Vec<usize>,
    /// Closing braces without an opening brace, in source order.
    pub unmatched_closing: Vec<Span>,
}

/// Locate literal block boundaries without expanding macros.
pub fn brace_blocks(source: &str) -> BraceBlocks {
    let tokens = lex(source);
    brace_blocks_from_commands(source, &tokens, &commands_from_tokens(&tokens))
}

/// Analyze the original source using the results of [`lex`] and [`commands_from_tokens`].
/// Only a leading `}` or a trailing `{` before the terminator is structural.
/// Braces in expressions and literal macro definitions stay within the command.
pub fn brace_blocks_from_commands(
    source: &str,
    tokens: &[Token],
    commands: &[Command],
) -> BraceBlocks {
    let mut result = BraceBlocks {
        command_depths: Vec::with_capacity(commands.len()),
        ..BraceBlocks::default()
    };
    let mut stack: Vec<usize> = Vec::new();
    for (index, command) in commands.iter().enumerate() {
        let mut code = command.code(tokens).into_iter().flatten();
        let first = code.next();
        let last = code
            .rfind(|token| token.kind != TokenKind::Semicolon)
            .or(first);

        // Close before recording depth and open afterwards, including for `} else {`.
        if let Some(close) = first.filter(|token| token.kind == TokenKind::RightBrace) {
            if let Some(block_index) = stack.pop() {
                let block = &mut result.blocks[block_index];
                block.close = Some(close.span);
                block.command_range.end = index + 1;
            } else {
                result.unmatched_closing.push(close.span);
            }
        }
        result.command_depths.push(stack.len());
        if let Some(open) = last.filter(|token| token.kind == TokenKind::LeftBrace)
            // An escaped \${ at the end of a command is literal text.
            && !source.get(..open.span.start).is_some_and(|s| s.ends_with("\\$"))
            && !command
                .head(source, tokens)
                .and_then(|head| source.get(head.name.start..head.name.end))
                .is_some_and(is_macro_definition)
        {
            stack.push(result.blocks.len());
            result.blocks.push(BraceBlock {
                open: open.span,
                close: None,
                command_range: index..commands.len(),
            });
        }
    }
    result
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramBlock {
    /// From the literal `program` keyword through the name, excluding prefixes and options.
    pub open: Span,
    /// Byte span of the program name as written.
    pub name: Span,
    /// The standalone `end` keyword, or `None` if still open at EOF.
    pub close: Option<Span>,
    /// Half-open command indices, including the definition and its `end` if present.
    pub command_range: Range<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProgramBlocks {
    /// Definitions in opening order, including unclosed programs.
    pub blocks: Vec<ProgramBlock>,
    /// Combined program and brace depth for each logical command.
    /// The definition and its `end` stay at the enclosing depth.
    pub command_depths: Vec<usize>,
}

/// Locate literal program definitions without expanding macros.
pub fn program_blocks(source: &str) -> ProgramBlocks {
    let tokens = lex(source);
    program_blocks_from_commands(source, &tokens, &commands_from_tokens(&tokens))
}

/// Analyze programs using an existing stream from [`lex`] and [`commands_from_tokens`].
pub fn program_blocks_from_commands(
    source: &str,
    tokens: &[Token],
    commands: &[Command],
) -> ProgramBlocks {
    let mut result = ProgramBlocks {
        blocks: Vec::new(),
        command_depths: brace_blocks_from_commands(source, tokens, commands).command_depths,
    };
    let mut stack: Vec<usize> = Vec::new();
    for (index, command) in commands.iter().enumerate() {
        let boundary = program_boundary(source, tokens, command);
        // An unrelated `end` (for example after Mata code) cannot close a brace.
        if let Some(ProgramBoundary::End(close)) = boundary
            && let Some(block_index) = stack.pop()
        {
            let block = &mut result.blocks[block_index];
            block.close = Some(close);
            block.command_range.end = index + 1;
        }
        result.command_depths[index] += stack.len();
        if let Some(ProgramBoundary::Define { open, name }) = boundary {
            stack.push(result.blocks.len());
            result.blocks.push(ProgramBlock {
                open,
                name,
                close: None,
                command_range: index..commands.len(),
            });
        }
    }
    result
}

enum ProgramBoundary {
    Define { open: Span, name: Span },
    End(Span),
}

fn program_boundary(source: &str, tokens: &[Token], command: &Command) -> Option<ProgramBoundary> {
    let head = command.head(source, tokens)?;
    let keyword = source.get(head.name.start..head.name.end)?;
    let mut tail = command
        .code(tokens)?
        .skip_while(|token| token.span.start < head.name.end)
        .filter(|token| token.kind != TokenKind::Semicolon || token.span.end != command.span.end);
    if keyword == "end" {
        return (head.prefixes.is_empty() && tail.next().is_none())
            .then_some(ProgramBoundary::End(head.name));
    }
    if abbreviations::command(keyword) != "program" {
        return None;
    }

    let first = tail.next()?;
    let word = source.get(first.span.start..first.span.end)?;
    // Explicit `define` allows a program named after a management subcommand.
    let name = if word.len() >= 2 && "define".starts_with(word) {
        tail.next()?
    } else if matches!(word, "di" | "dir" | "drop" | "plugin") || "list".starts_with(word) {
        return None;
    } else {
        first
    };
    if name.kind != TokenKind::Word {
        return None;
    }
    if let Some(next) = tail.next() {
        // A plugin is loaded immediately and has no body to match with `end`.
        if next.kind != TokenKind::Comma
            || command.options(source, tokens)?.items.iter().any(|item| {
                source
                    .get(item.name.start..item.name.end)
                    .is_some_and(|option| option.len() >= 4 && "plugin".starts_with(option))
            })
        {
            return None;
        }
    }
    Some(ProgramBoundary::Define {
        open: Span {
            start: head.name.start,
            end: name.span.end,
        },
        name: name.span,
    })
}
