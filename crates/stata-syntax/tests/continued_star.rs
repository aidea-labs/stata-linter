use stata_syntax::{TokenKind, lex};

fn assert_tokens(source: &str, expected: &[(TokenKind, &str)]) {
    let tokens = lex(source);
    let mut cursor = 0;
    assert_eq!(tokens.len(), expected.len());
    for (token, &(kind, text)) in tokens.iter().zip(expected) {
        assert_eq!(token.kind, kind);
        assert_eq!(token.span.start, cursor);
        assert_eq!(&source[token.span.start..token.span.end], text);
        cursor = token.span.end;
    }
    assert_eq!(cursor, source.len());
}

#[test]
fn multiplication_on_a_continued_line_stays_in_the_command() {
    assert_tokens(
        "display 2 /// x\r\n ///\n\t/**/ * 3\r* 注释",
        &[
            (TokenKind::Word, "display"),
            (TokenKind::Whitespace, " "),
            (TokenKind::Number, "2"),
            (TokenKind::Whitespace, " "),
            (TokenKind::ContinuationComment, "/// x"),
            (TokenKind::Newline, "\r\n"),
            (TokenKind::Whitespace, " "),
            (TokenKind::ContinuationComment, "///"),
            (TokenKind::Newline, "\n"),
            (TokenKind::Whitespace, "\t"),
            (TokenKind::BlockComment, "/**/"),
            (TokenKind::Whitespace, " "),
            (TokenKind::Operator, "*"),
            (TokenKind::Whitespace, " "),
            (TokenKind::Number, "3"),
            (TokenKind::Newline, "\r"),
            (TokenKind::StarComment, "* 注释"),
        ],
    );
}

#[test]
fn continued_star_comments_preserve_each_physical_line() {
    assert_tokens(
        "///\n * 注释 /// text\r\n续行 ///\r///\n  \"ignored\ndisplay",
        &[
            (TokenKind::ContinuationComment, "///"),
            (TokenKind::Newline, "\n"),
            (TokenKind::Whitespace, " "),
            (TokenKind::StarComment, "* 注释 /// text"),
            (TokenKind::Newline, "\r\n"),
            (TokenKind::StarComment, "续行 ///"),
            (TokenKind::Newline, "\r"),
            (TokenKind::StarComment, "///"),
            (TokenKind::Newline, "\n"),
            (TokenKind::StarComment, "  \"ignored"),
            (TokenKind::Newline, "\n"),
            (TokenKind::Word, "display"),
        ],
    );
}
