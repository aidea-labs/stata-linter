use stata_syntax::{TokenKind, lex};

fn assert_numbers(source: &str, expected: &[&str]) {
    let mut cursor = 0;
    let mut numbers = Vec::new();
    for token in lex(source) {
        assert_eq!(token.span.start, cursor);
        let text = &source[token.span.start..token.span.end];
        assert!(!text.is_empty());
        if token.kind == TokenKind::Number {
            numbers.push(text);
        }
        cursor = token.span.end;
    }
    assert_eq!(cursor, source.len());
    assert_eq!(numbers, expected, "{source:?}");
}

#[test]
fn decimal_literals_keep_their_original_spelling() {
    assert_numbers(
        "0,00123,12.030,.45,6.,999999999999999999999999",
        &[
            "0",
            "00123",
            "12.030",
            ".45",
            "6.",
            "999999999999999999999999",
        ],
    );
}

#[test]
fn only_exponent_signs_belong_to_numbers() {
    assert_numbers(
        "-2+3e4-1.25E-03 +.4e+5 -6.e2",
        &["2", "3e4", "1.25E-03", ".4e+5", "6.e2"],
    );
}

#[test]
fn names_and_factor_levels_preserve_their_boundaries() {
    let source = "x12 _v3 变量9 ib2.year 2.group 12.educ 3.地区";
    let actual: Vec<_> = lex(source)
        .into_iter()
        .filter(|t| t.kind != TokenKind::Whitespace)
        .map(|t| &source[t.span.start..t.span.end])
        .collect();
    assert_eq!(
        actual,
        [
            "x12", "_v3", "变量9", "ib2", ".", "year", "2", ".", "group", "12", ".", "educ", "3",
            ".", "地区"
        ]
    );
    assert_numbers(source, &["2", "12", "3"]);
    assert_numbers("2.e3_score 4.`name' 5.$group", &["2", "4", "5"]);
}

#[test]
fn incomplete_exponents_and_missing_values_are_not_part_of_numbers() {
    assert_numbers(
        ". .a .z 1e 2E+ 3.4e- .5e+x 6e-\r\n7 8E+",
        &["1", "2", "3.4", ".5", "6", "7", "8"],
    );
}

#[test]
fn numbers_do_not_split_macros_strings_or_comments() {
    assert_numbers(
        "显示 `1' $v2 ${v3} \"4.5\" /* 6 */ 7e2 // .8\n* 9\n10",
        &["7e2", "10"],
    );
}
