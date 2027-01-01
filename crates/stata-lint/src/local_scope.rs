use std::{
    collections::{HashMap, HashSet},
    string::String,
};

use stata_syntax::{
    Command, ProgramBlock, ProgramBlocks, Token, TokenKind::*, abbreviations, global_macros,
    local_macros,
};

use crate::{Diagnostic, Severity};

fn text(source: &str, token: Token) -> &str {
    &source[token.span.start..token.span.end]
}

// A literal fragment of a computed name is not itself a declaration.
fn literal(source: &str, token: Token) -> Option<&str> {
    (token.kind == Word
        && !source[..token.span.start].ends_with(['\'', '}'])
        && !source[token.span.end..].starts_with(['`', '$']))
    .then(|| text(source, token))
}

// Unlike regular command options, syntax descriptors can sit inside [, ...].
// Parenthesized type constraints and defaults are not macro names.
fn syntax_names(source: &str, mut args: &[Token], mut define: impl FnMut(&str)) {
    let mut options = false;
    while let Some((&token, rest)) = args.split_first() {
        args = rest;
        if token.kind == Comma {
            options = true;
            continue;
        }
        if options && text(source, token) == "*" {
            define("options");
            continue;
        }
        let mut spec = &[][..];
        if args.first().is_some_and(|t| t.kind == LeftParen) {
            let Some(close) = args.iter().position(|t| t.kind == RightParen) else {
                break;
            };
            spec = &args[1..close];
            args = &args[close + 1..];
        }
        let Some(word) = literal(source, token) else {
            continue;
        };
        if options {
            // In noCONStant, "no" changes the default and CONStant names the macro.
            let name = word.strip_prefix("no").unwrap_or(word);
            let name: String = name.chars().take(31).collect();
            define(&name.to_lowercase());
            continue;
        }
        match word {
            "varlist" | "varname" => define("varlist"),
            "newvarlist" | "newvarname" => {
                define("varlist");
                define("typlist");
            }
            "anything" | "name" | "namelist" => {
                let default = if word == "anything" {
                    "anything"
                } else {
                    "namelist"
                };
                if let Some(alias) = spec
                    .windows(3)
                    .find(|s| text(source, s[0]) == "name" && text(source, s[1]) == "=")
                {
                    if let Some(name) = literal(source, alias[2]) {
                        define(name);
                    }
                } else {
                    define(default);
                }
            }
            "if" | "in" | "using" | "exp" => define(word),
            "aw" | "fw" | "iw" | "pw" | "aweight" | "fweight" | "iweight" | "pweight" => {
                define("weight");
                define("exp");
            }
            _ => {}
        }
    }
}

fn definitions(source: &str, tokens: &[Token], command: &Command, mut define: impl FnMut(&str)) {
    let Some(head) = command.head(source, tokens) else {
        return;
    };
    let name = abbreviations::command(&source[head.name.start..head.name.end]);
    let mut args = tokens[command.token_range.clone()]
        .iter()
        .copied()
        .filter(|t| {
            t.span.start >= head.name.end
                && !matches!(
                    t.kind,
                    Whitespace
                        | Newline
                        | ContinuationComment
                        | BlockComment
                        | SlashComment
                        | Semicolon
                )
        });
    match name {
        "local" | "marksample" | "unab" | "fvunab" | "tsunab" => {
            if let Some(name) = args.next().and_then(|t| literal(source, t)) {
                define(name);
            }
        }
        "args" | "tempfile" | "tempvar" | "tempname" | "gettoken" => {
            for token in args.take_while(|t| !matches!(t.kind, Colon | Comma)) {
                if let Some(name) = literal(source, token) {
                    define(name);
                }
            }
        }
        "syntax" => syntax_names(source, &args.collect::<Vec<_>>(), define),
        "foreach" | "forvalues" => {
            if let Some(variable) = args.next().and_then(|t| literal(source, t))
                && let Some(separator) = args.next()
                && args.next_back().is_some_and(|t| t.kind == LeftBrace)
            {
                match (name, text(source, separator)) {
                    // An empty literal list is valid, but "of" needs a list type.
                    ("foreach", "in") => define(variable),
                    ("foreach", "of") | ("forvalues", "=") if args.next().is_some() => {
                        define(variable)
                    }
                    _ => {}
                }
            }
        }
        "levelsof" => {
            let Some(options) = command.options(source, tokens) else {
                return;
            };
            for option in options.items {
                if matches!(
                    &source[option.name.start..option.name.end],
                    "loc" | "loca" | "local"
                ) && let Some(span) = option.argument
                {
                    define(source[span.start..span.end].trim());
                }
            }
        }
        _ => {}
    }
}

// Keep complete literal references, including those inside compound strings.
// The lexer also reports overlapping inner references in computed names.
fn references(source: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut globals = if source.contains("${") {
        global_macros(source)
    } else {
        Vec::new()
    }
    .into_iter()
    .peekable();
    let mut end = 0;
    local_macros(source).into_iter().filter_map(move |token| {
        let offset = token.span.start;
        if offset < end {
            return None;
        }
        end = token.span.end;
        while globals.next_if(|g| g.span.end <= offset).is_some() {}
        if token.kind != LocalMacro || globals.peek().is_some_and(|g| g.span.start <= offset) {
            return None;
        }
        let name = &source[offset + 1..end - 1];
        (!name.contains('`') && !name.starts_with('*') && !name.bytes().all(|b| b.is_ascii_digit()))
            .then_some((offset, name))
    })
}

pub(super) fn check(
    source: &str,
    tokens: &[Token],
    commands: &[Command],
    programs: &ProgramBlocks,
    raw_arguments: &[Option<crate::protected::RawArguments>],
    diagnostics: &mut Vec<Diagnostic>,
) {
    if !source.contains('`') {
        return;
    }
    let mut refs = references(source).peekable();
    if refs.peek().is_none() {
        return;
    }
    let mut blocks = programs.blocks.iter().peekable();
    let mut active: Vec<&ProgramBlock> = Vec::new();
    let mut defined: HashMap<String, HashSet<usize>> = HashMap::new();
    let mut unresolved = Vec::new();
    for (index, command) in commands.iter().enumerate() {
        // Each program has its own locals, even at the same nesting depth.
        // Ordinary braces do not introduce a new local macro scope.
        while active.last().is_some_and(|b| b.command_range.end <= index) {
            active.pop();
        }
        let scope = active.last().map_or(0, |b| b.command_range.start + 1);
        if let Some(block) = blocks.next_if(|b| b.command_range.start == index) {
            active.push(block);
        }
        // Stata expands the command before assigning its targets.
        while let Some((offset, name)) = refs.next_if(|(offset, _)| *offset < command.span.end) {
            if offset >= command.span.start
                && !defined.get(name).is_some_and(|s| s.contains(&scope))
            {
                unresolved.push((offset, name, scope));
            }
        }
        // Macros still expand in a program call, but its literal arguments
        // cannot declare locals in the caller's scope.
        if raw_arguments[index]
            .as_ref()
            .is_some_and(|raw| raw.local_program)
        {
            continue;
        }
        definitions(source, tokens, command, |name| {
            defined.entry(name.to_owned()).or_default().insert(scope);
        });
    }
    for (offset, name, scope) in unresolved {
        // No evidence in this file: it may be supplied by the caller.
        let Some(scopes) = defined.get(name) else {
            continue;
        };
        diagnostics.push(Diagnostic {
            severity: Severity::Warning,
            code: "ST022",
            message: if scopes.contains(&scope) {
                "Local macro is referenced before its first definition in this scope"
            } else {
                "Local macro is defined only in another scope. Define it here or pass it as an argument"
            },
            offset,
        });
    }
}
