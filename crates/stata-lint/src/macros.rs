use stata_syntax::{Token, TokenKind::*, local_macros};

use crate::{Diagnostic, Severity};

// The lexer stops at a nested global or inline computation, even when the
// outer name is complete. Only inspect adjacent pieces of the same name.
fn computed_name(source: &str, token: &Token, following: &[Token]) -> bool {
    let mut end = token.span.end;
    let next = following.first().map(|t| t.kind);
    if next == Some(UnterminatedGlobalMacro) {
        // Check the inner name on its own rather than cascading through it.
        return true;
    }
    if next == Some(GlobalMacro) {
        for part in following
            .iter()
            .take_while(|t| matches!(t.kind, GlobalMacro | LocalMacro | Word | Number))
        {
            end = part.span.end;
        }
        let close = if token.kind == UnterminatedGlobalMacro {
            '}'
        } else {
            '\''
        };
        if source[end..].starts_with(close) {
            return true;
        }
    }

    let rest = &source[end..];
    if rest.starts_with('(') {
        return source[token.span.start..end]
            .rsplit_once('`')
            .is_some_and(|(_, name)| matches!(name, "macval" | "r" | "e" | "s" | "c"));
    }
    ["`=", "`:", "`++", "`--", "++'", "--'"]
        .iter()
        .any(|prefix| rest.starts_with(prefix))
}

pub(super) fn check(source: &str, token: &Token, following: &[Token]) -> Option<Diagnostic> {
    let mut offset = token.span.start;
    if token.kind == GlobalMacro {
        // In ${prefix`i} the global is closed but the local is not. Use the
        // outermost open reference only, and never search inside strings.
        let name = &source[offset..token.span.end];
        if !name.contains('`') {
            return None;
        }
        offset += local_macros(name)
            .into_iter()
            .find(|part| part.kind == UnterminatedLocalMacro)?
            .span
            .start;
    } else if computed_name(source, token, following) {
        return None;
    }
    let (code, message) = if token.kind == UnterminatedGlobalMacro {
        ("ST010", "Unterminated global macro reference")
    } else {
        ("ST009", "Unterminated local macro reference")
    };
    Some(Diagnostic {
        severity: Severity::Error,
        code,
        message,
        offset,
    })
}
