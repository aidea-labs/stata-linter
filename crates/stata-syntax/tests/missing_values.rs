use stata_syntax::{TokenKind, lex};

fn assert_missing(source: &str, expected: &[&str]) {
    let mut cursor = 0;
    let mut missing = Vec::new();
    for token in lex(source) {
        assert_eq!(token.span.start, cursor);
        let text = &source[token.span.start..token.span.end];
        assert!(!text.is_empty());
        if token.kind == TokenKind::MissingValue {
            missing.push(text);
        }
        cursor = token.span.end;
    }
    assert_eq!(cursor, source.len());
    assert_eq!(missing, expected, "{source:?}");
}

#[test]
fn system_and_extended_missing_values_are_single_tokens() {
    assert_missing(".", &["."]);
    for letter in 'a'..='z' {
        let value = format!(".{letter}");
        assert_missing(&value, &[&value]);
    }
    assert_missing(
        "变量<. & x!=.a\r\nreplace y=cond(x==.z,.b,.)",
        &[".", ".a", ".z", ".b", "."],
    );
}

#[test]
fn decimals_and_dotted_names_keep_their_boundaries() {
    use TokenKind::*;
    let source = ".5 2. 3.e4 2.a i.x L.y 变量.z";
    let actual: Vec<_> = lex(source)
        .into_iter()
        .filter(|t| t.kind != Whitespace)
        .map(|t| (t.kind, &source[t.span.start..t.span.end]))
        .collect();
    assert_eq!(
        actual,
        [
            (Number, ".5"),
            (Number, "2."),
            (Number, "3.e4"),
            (Number, "2"),
            (Other, "."),
            (Word, "a"),
            (Word, "i"),
            (Other, "."),
            (Word, "x"),
            (Word, "L"),
            (Other, "."),
            (Word, "y"),
            (Word, "变量"),
            (Other, "."),
            (Word, "z"),
        ]
    );
    assert_missing("c.x##i.a ib(last).y L(1/3).z F2.a x. `p'.a ${p}.b", &[]);
    assert_missing(".A .ab .a1 .x_ ._ .变量 .z尾 ... .a.b", &[]);
}

#[test]
fn strings_and_comments_hide_missing_values() {
    let source = r#"* .a ///
    .b
display ".c" `".d"' /* .e */ .f // .g"#;
    assert_missing(source, &[".f"]);
}
