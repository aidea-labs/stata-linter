use TokenKind::*;
use stata_syntax::{TokenKind, lex, local_macros};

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

fn assert_macros(source: &str, expected: &[(TokenKind, &str)]) {
    let macros = local_macros(source);
    assert_eq!(macros.len(), expected.len(), "{source:?}");
    let mut cursor = 0;
    for (token, &(kind, text)) in macros.iter().zip(expected) {
        assert_eq!(token.kind, kind);
        assert!(token.span.start >= cursor);
        assert_eq!(&source[token.span.start..token.span.end], text);
        cursor = token.span.start + 1;
    }
}

#[test]
fn adjacent_names_and_positional_arguments_are_distinct_tokens() {
    let source = "前`变量'`_x2'`0'`1'`12'`*'后,y";
    assert_tokens(
        source,
        &[
            (Word, "前"),
            (LocalMacro, "`变量'"),
            (LocalMacro, "`_x2'"),
            (LocalMacro, "`0'"),
            (LocalMacro, "`1'"),
            (LocalMacro, "`12'"),
            (LocalMacro, "`*'"),
            (Word, "后"),
            (Comma, ","),
            (Word, "y"),
        ],
    );
    assert_eq!(local_macros(source), lex(source)[1..=6]);
}

#[test]
fn nested_names_have_one_outer_token_and_individual_reference_spans() {
    let outer = "`v``i''_`2'尾'";
    let source = format!("{outer}`next'");
    assert_tokens(&source, &[(LocalMacro, outer), (LocalMacro, "`next'")]);
    assert_macros(
        &source,
        &[
            (LocalMacro, outer),
            (LocalMacro, "``i''"),
            (LocalMacro, "`i'"),
            (LocalMacro, "`2'"),
            (LocalMacro, "`next'"),
        ],
    );
}

#[test]
fn quoted_references_do_not_split_plain_or_nested_compound_strings() {
    let plain = r#""中文 `name'`1' // `open""#;
    let compound = r#"`"Stata's `"inner `p`n''"' "quoted" `last"'"#;
    let source = format!("{plain}{compound},`x'");
    assert_tokens(
        &source,
        &[
            (String, plain),
            (String, compound),
            (Comma, ","),
            (LocalMacro, "`x'"),
        ],
    );
    assert_macros(
        &source,
        &[
            (LocalMacro, "`name'"),
            (LocalMacro, "`1'"),
            (UnterminatedLocalMacro, "`open"),
            (LocalMacro, "`p`n''"),
            (LocalMacro, "`n'"),
            (UnterminatedLocalMacro, "`last"),
            (LocalMacro, "`x'"),
        ],
    );
}

#[test]
fn open_references_leave_command_boundaries_and_following_lines_intact() {
    for newline in ["\r", "\n", "\r\n"] {
        let source = format!("`a`b',x `open + `ok'{newline}`next' `a`b");
        assert_tokens(
            &source,
            &[
                (UnterminatedLocalMacro, "`a`b'"),
                (Comma, ","),
                (Word, "x"),
                (Whitespace, " "),
                (UnterminatedLocalMacro, "`open"),
                (Whitespace, " "),
                (Operator, "+"),
                (Whitespace, " "),
                (LocalMacro, "`ok'"),
                (Newline, newline),
                (LocalMacro, "`next'"),
                (Whitespace, " "),
                (UnterminatedLocalMacro, "`a`b"),
            ],
        );
        assert_macros(
            &source,
            &[
                (UnterminatedLocalMacro, "`a`b'"),
                (LocalMacro, "`b'"),
                (UnterminatedLocalMacro, "`open"),
                (LocalMacro, "`ok'"),
                (LocalMacro, "`next'"),
                (UnterminatedLocalMacro, "`a`b"),
                (UnterminatedLocalMacro, "`b"),
            ],
        );
        let source = format!("`broken{newline}\"open `inside'");
        assert_tokens(
            &source,
            &[
                (UnterminatedLocalMacro, "`broken"),
                (Newline, newline),
                (UnterminatedString, "\"open `inside'"),
            ],
        );
        assert_macros(
            &source,
            &[
                (UnterminatedLocalMacro, "`broken"),
                (LocalMacro, "`inside'"),
            ],
        );
    }
}

#[test]
fn comments_hide_references_including_continued_lines_and_nested_blocks() {
    let source = r#"* `star' ///
    "`continued'"
display `code' /// `more'
    * `factor' // `line'
`broken/* `outer' /* `inner' */ */`last' /* `unfinished'"#;
    assert_macros(
        source,
        &[
            (LocalMacro, "`code'"),
            (LocalMacro, "`factor'"),
            (UnterminatedLocalMacro, "`broken"),
            (LocalMacro, "`last'"),
        ],
    );
}

#[test]
fn escaped_references_and_other_backtick_constructs_are_not_local_names() {
    let source = r#"\`literal' "\`text' \\`path'" `=`value'+1' `: word 1 of `list''"#;
    assert_macros(
        source,
        &[
            (LocalMacro, "`path'"),
            (LocalMacro, "`value'"),
            (LocalMacro, "`list'"),
        ],
    );
}
