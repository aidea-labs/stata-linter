use stata_syntax::{TokenKind, lex};

fn assert_tokens(source: &str, expected: &[(TokenKind, &str)]) {
    let tokens = lex(source);
    assert_eq!(tokens.len(), expected.len(), "{source:?}");
    let mut cursor = 0;
    for (token, &(kind, text)) in tokens.iter().zip(expected) {
        assert_eq!(token.kind, kind);
        assert_eq!(token.span.start, cursor);
        assert_eq!(&source[token.span.start..token.span.end], text);
        cursor = token.span.end;
    }
    assert_eq!(cursor, source.len());
}

#[test]
fn compound_quotes_preserve_the_whole_literal_and_following_code() {
    for literal in [
        r#"`""'"#,
        r#"`"Data from Stata's "auto" example"'"#,
        r#"`"中文 " /// // /* * , `name' "'"#,
        r#"`"outer `"middle `"inner"' // "' /* tail"'"#,
    ] {
        assert_tokens(
            &format!("变量,{literal},x // comment"),
            &[
                (TokenKind::Word, "变量"),
                (TokenKind::Comma, ","),
                (TokenKind::String, literal),
                (TokenKind::Comma, ","),
                (TokenKind::Word, "x"),
                (TokenKind::Whitespace, " "),
                (TokenKind::SlashComment, "// comment"),
            ],
        );
    }
}

#[test]
fn open_compound_quotes_stop_before_each_line_ending_or_at_eof() {
    for literal in [r#"`""#, r#"`"open "ordinary""#, r#"`"外 `"内"' ///"#] {
        assert_tokens(literal, &[(TokenKind::UnterminatedString, literal)]);
        for newline in ["\n", "\r", "\r\n"] {
            assert_tokens(
                &format!("{literal}{newline}display"),
                &[
                    (TokenKind::UnterminatedString, literal),
                    (TokenKind::Newline, newline),
                    (TokenKind::Word, "display"),
                ],
            );
        }
    }
}

#[test]
fn macro_references_and_plain_quotes_keep_their_boundaries() {
    assert_tokens(
        r#"`name'"`name'"`"a"'`"b"'"#,
        &[
            (TokenKind::LocalMacro, "`name'"),
            (TokenKind::String, r#""`name'""#),
            (TokenKind::String, r#"`"a"'"#),
            (TokenKind::String, r#"`"b"'"#),
        ],
    );
}
