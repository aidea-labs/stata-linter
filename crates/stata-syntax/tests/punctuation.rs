use TokenKind::*;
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
fn adjacent_delimiters_keep_their_direction_and_byte_spans() {
    assert_tokens(
        "组:{f(x[1],.a);}",
        &[
            (Word, "组"),
            (Colon, ":"),
            (LeftBrace, "{"),
            (Word, "f"),
            (LeftParen, "("),
            (Word, "x"),
            (LeftBracket, "["),
            (Number, "1"),
            (RightBracket, "]"),
            (Comma, ","),
            (MissingValue, ".a"),
            (RightParen, ")"),
            (Semicolon, ";"),
            (RightBrace, "}"),
        ],
    );
}

#[test]
fn macro_braces_stay_with_the_reference() {
    assert_tokens(
        "{${v`i'}[`n']}",
        &[
            (LeftBrace, "{"),
            (GlobalMacro, "${v`i'}"),
            (LeftBracket, "["),
            (LocalMacro, "`n'"),
            (RightBracket, "]"),
            (RightBrace, "}"),
        ],
    );
}

#[test]
fn strings_and_comments_hide_punctuation() {
    for (kind, source) in [
        (String, r#""()[]{},:;""#),
        (String, r#"`"()[]{},:;"'"#),
        (StarComment, "* ()[]{},:;"),
        (SlashComment, "// ()[]{},:;"),
        (ContinuationComment, "/// ()[]{},:;"),
        (BlockComment, "/* ()[]{},:; */"),
    ] {
        assert_tokens(source, &[(kind, source)]);
    }
}
