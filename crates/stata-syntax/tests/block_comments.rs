use stata_syntax::{TokenKind, lex};

fn assert_tokens(source: &str, expected: &[(TokenKind, &str)]) {
    let tokens = lex(source);
    assert_eq!(tokens.len(), expected.len());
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
fn nested_multiline_comment_preserves_surrounding_code() {
    assert_tokens(
        "x/* 注释 \"\r\n/* inner /* deep */ */\n// */y/**/,z",
        &[
            (TokenKind::Word, "x"),
            (
                TokenKind::BlockComment,
                "/* 注释 \"\r\n/* inner /* deep */ */\n// */",
            ),
            (TokenKind::Word, "y"),
            (TokenKind::BlockComment, "/**/"),
            (TokenKind::Comma, ","),
            (TokenKind::Word, "z"),
        ],
    );
}

#[test]
fn open_block_comment_consumes_the_remainder_of_the_source() {
    for source in [
        "/*",
        "/*/",
        "/* \"\r\n/* inner */\r中文",
        "/* /* still open",
    ] {
        assert_tokens(source, &[(TokenKind::UnterminatedBlockComment, source)]);
    }
}

#[test]
fn block_markers_inside_strings_and_line_comments_are_ignored() {
    assert_tokens(
        "\"/*\"\n* /*\n// /*\n/// /*",
        &[
            (TokenKind::String, "\"/*\""),
            (TokenKind::Newline, "\n"),
            (TokenKind::StarComment, "* /*"),
            (TokenKind::Newline, "\n"),
            (TokenKind::SlashComment, "// /*"),
            (TokenKind::Newline, "\n"),
            (TokenKind::ContinuationComment, "/// /*"),
        ],
    );
}

#[test]
fn block_comments_preserve_the_context_of_a_following_star() {
    assert_tokens(
        "/**/ * comment\nx/*\n*/ * y",
        &[
            (TokenKind::BlockComment, "/**/"),
            (TokenKind::Whitespace, " "),
            (TokenKind::StarComment, "* comment"),
            (TokenKind::Newline, "\n"),
            (TokenKind::Word, "x"),
            (TokenKind::BlockComment, "/*\n*/"),
            (TokenKind::Whitespace, " "),
            (TokenKind::Operator, "*"),
            (TokenKind::Whitespace, " "),
            (TokenKind::Word, "y"),
        ],
    );
}
