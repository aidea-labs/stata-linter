use crate::Span;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Delimiter {
    #[default]
    Newline,
    Semicolon,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Word,
    /// The `#delimit` keyword. Its argument remains a separate token.
    Delimit(Delimiter),
    /// A single Mata invocation, including `mata` and its optional colon.
    MataInline,
    /// An opaque Mata session, from `mata` through its standalone `end`.
    MataBlock,
    /// A Mata session extending to EOF without a standalone `end`.
    UnterminatedMataBlock,
    /// A single Python invocation, including the `python:` prefix.
    PythonInline,
    /// An opaque Python session, from `python` through its standalone `end`.
    PythonBlock,
    /// A Python session extending to EOF without a standalone `end`.
    UnterminatedPythonBlock,
    /// Raw observations following an `input` command, through its standalone
    /// `end` or EOF. The header remains ordinary Stata code.
    InputData,
    Number,
    MissingValue,
    Whitespace,
    Newline,
    StarComment,
    SlashComment,
    ContinuationComment,
    BlockComment,
    UnterminatedBlockComment,
    String,
    UnterminatedString,
    LocalMacro,
    UnterminatedLocalMacro,
    GlobalMacro,
    UnterminatedGlobalMacro,
    Operator,
    LeftParen,
    RightParen,
    LeftBracket,
    RightBracket,
    LeftBrace,
    RightBrace,
    Comma,
    Colon,
    Semicolon,
    Other,
}

impl TokenKind {
    pub fn is_mata(self) -> bool {
        matches!(
            self,
            Self::MataInline | Self::MataBlock | Self::UnterminatedMataBlock
        )
    }

    pub fn is_python(self) -> bool {
        matches!(
            self,
            Self::PythonInline | Self::PythonBlock | Self::UnterminatedPythonBlock
        )
    }

    pub(crate) fn embedded_keyword(self) -> Option<&'static str> {
        if self.is_mata() {
            Some("mata")
        } else if self.is_python() {
            Some("python")
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

/// Shared by the scanner (for leading stars) and command grouping.
#[derive(Default)]
pub(crate) struct DelimiterState {
    pub(crate) mode: Delimiter,
    directive: bool,
    continued: bool,
    embedded_closed: bool,
}

impl DelimiterState {
    /// Advance by one token and report whether it ends the current command.
    pub(crate) fn advance(&mut self, kind: TokenKind) -> bool {
        let ends_command = match kind {
            TokenKind::Delimit(mode) => {
                self.mode = mode;
                self.directive = true;
                false
            }
            // A reset directive may itself end with the previous delimiter.
            TokenKind::Semicolon => self.mode == Delimiter::Semicolon || self.directive,
            // An embedded session may return to semicolon mode with a bare end.
            TokenKind::Newline => {
                (self.mode == Delimiter::Newline || self.embedded_closed) && !self.continued
            }
            _ => false,
        };
        self.continued = kind == TokenKind::ContinuationComment;
        if matches!(kind, TokenKind::MataBlock | TokenKind::PythonBlock) {
            self.embedded_closed = true;
        }
        if ends_command {
            self.directive = false;
            self.embedded_closed = false;
        }
        ends_command
    }
}
