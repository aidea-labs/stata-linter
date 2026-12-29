use stata_syntax::{TokenKind, lex};

#[test]
fn lex_regression_command() {
    let source = "regress wage age, robust";
    let tokens = lex(source);

    let actual: Vec<_> = tokens
        .iter()
        .filter(|t| t.kind != TokenKind::Whitespace)
        .map(|t| {
            (
                &t.kind,
                &source[t.span.start..t.span.end],
                t.span.start,
                t.span.end,
            )
        })
        .collect();

    assert_eq!(
        actual,
        vec![
            (&TokenKind::Word, "regress", 0, 7),
            (&TokenKind::Word, "wage", 8, 12),
            (&TokenKind::Word, "age", 13, 16),
            (&TokenKind::Comma, ",", 16, 17),
            (&TokenKind::Word, "robust", 18, 24),
        ]
    );
}

#[test]
fn tokens_preserve_source() {
    for source in [
        "",
        "  regress wage age, robust  ",
        "display \"中文\"",
        "// 注释 \"\r\nregress wage /// \"\r age\n//",
    ] {
        let tokens = lex(source);
        let mut cursor = 0;
        for t in tokens {
            assert_eq!(t.span.start, cursor);
            assert!(t.span.end > cursor);
            assert!(t.span.end <= source.len());
            assert!(source.is_char_boundary(t.span.end));
            cursor = t.span.end;
        }
        assert_eq!(cursor, source.len());
    }
}

#[test]
fn lex_newlines_and_strings() {
    let source = "display \"hello, world\"\r\nsummarize wage\n";
    let actual: Vec<_> = lex(source)
        .into_iter()
        .filter(|t| t.kind != TokenKind::Whitespace)
        .map(|t| (t.kind, &source[t.span.start..t.span.end]))
        .collect();

    assert_eq!(
        actual,
        vec![
            (TokenKind::Word, "display"),
            (TokenKind::String, "\"hello, world\""),
            (TokenKind::Newline, "\r\n"),
            (TokenKind::Word, "summarize"),
            (TokenKind::Word, "wage"),
            (TokenKind::Newline, "\n"),
        ]
    );
}

#[test]
fn lex_star_comments_at_line_start() {
    let source = "*\r\n \t* 注释 \"\r** heading\n*end";
    let actual: Vec<_> = lex(source)
        .into_iter()
        .map(|t| (t.kind, &source[t.span.start..t.span.end]))
        .collect();

    assert_eq!(
        actual,
        vec![
            (TokenKind::StarComment, "*"),
            (TokenKind::Newline, "\r\n"),
            (TokenKind::Whitespace, " \t"),
            (TokenKind::StarComment, "* 注释 \""),
            (TokenKind::Newline, "\r"),
            (TokenKind::StarComment, "** heading"),
            (TokenKind::Newline, "\n"),
            (TokenKind::StarComment, "*end"),
        ]
    );
}

#[test]
fn stars_inside_commands_are_not_comments() {
    let source = "display 2 * 3\nkeep wage*\ndisplay \"*\"";
    let actual: Vec<_> = lex(source)
        .into_iter()
        .filter(|t| source[t.span.start..t.span.end].contains('*'))
        .map(|t| t.kind)
        .collect();

    assert_eq!(
        actual,
        [TokenKind::Operator, TokenKind::Operator, TokenKind::String]
    );
}

#[test]
fn lex_slash_and_continuation_comments() {
    let source = "//\"注释 ///\r\n \t///\"\rregress wage /// \"\n age\t// \"\n///\n//";
    let actual: Vec<_> = lex(source)
        .into_iter()
        .map(|t| (t.kind, &source[t.span.start..t.span.end]))
        .collect();

    assert_eq!(
        actual,
        [
            (TokenKind::SlashComment, "//\"注释 ///"),
            (TokenKind::Newline, "\r\n"),
            (TokenKind::Whitespace, " \t"),
            (TokenKind::ContinuationComment, "///\""),
            (TokenKind::Newline, "\r"),
            (TokenKind::Word, "regress"),
            (TokenKind::Whitespace, " "),
            (TokenKind::Word, "wage"),
            (TokenKind::Whitespace, " "),
            (TokenKind::ContinuationComment, "/// \""),
            (TokenKind::Newline, "\n"),
            (TokenKind::Whitespace, " "),
            (TokenKind::Word, "age"),
            (TokenKind::Whitespace, "\t"),
            (TokenKind::SlashComment, "// \""),
            (TokenKind::Newline, "\n"),
            (TokenKind::ContinuationComment, "///"),
            (TokenKind::Newline, "\n"),
            (TokenKind::SlashComment, "//"),
        ]
    );
}

#[test]
fn slashes_in_strings_urls_and_expressions_are_not_comments() {
    let source = "display \" // and /// \" https://example.com file:///tmp x//y x///z / \"open";
    let tokens = lex(source);
    assert!(tokens.iter().all(|t| !matches!(
        t.kind,
        TokenKind::SlashComment | TokenKind::ContinuationComment
    )));
    let strings: Vec<_> = tokens
        .iter()
        .filter(|t| matches!(t.kind, TokenKind::String | TokenKind::UnterminatedString))
        .map(|t| (t.kind, &source[t.span.start..t.span.end]))
        .collect();

    assert_eq!(
        strings,
        [
            (TokenKind::String, "\" // and /// \""),
            (TokenKind::UnterminatedString, "\"open"),
        ]
    );
}
