use stata_syntax::{TokenKind, lex};

fn assert_operators(source: &str, expected: &[&str]) {
    let mut cursor = 0;
    let mut operators = Vec::new();
    for token in lex(source) {
        assert_eq!(token.span.start, cursor);
        let text = &source[token.span.start..token.span.end];
        assert!(!text.is_empty());
        if token.kind == TokenKind::Operator {
            operators.push(text);
        }
        cursor = token.span.end;
    }
    assert_eq!(cursor, source.len());
    assert_eq!(operators, expected, "{source:?}");
}

#[test]
fn arithmetic_and_assignment_leave_exponent_signs_in_numbers() {
    assert_operators("值=-1.2e-3+.5E+2*x/y^2", &["=", "-", "+", "*", "/", "^"]);
    assert_operators("1e- 2E+ .5e+x", &["-", "+", "+"]);
}

#[test]
fn comparisons_and_logical_operators_keep_their_exact_spelling() {
    assert_operators(
        "a==b&c!=.a|d~=.&!e|~f",
        &["==", "&", "!=", "|", "~=", "&", "!", "|", "~"],
    );
    assert_operators("a<b&b<=c|d>e&f>=g", &["<", "&", "<=", "|", ">", "&", ">="]);
    assert_operators("x===y ! =z >/* gap */=", &["==", "=", "!", "=", ">", "="]);
}

#[test]
fn interactions_preserve_factor_names_and_levels() {
    assert_operators("regress y i.组别##c.age#2.year", &["##", "#"]);
    assert_operators("x###y # #", &["##", "#", "#", "#"]);
}

#[test]
fn comments_take_precedence_over_multiplication_and_division() {
    assert_operators(
        "* x>=y\r\nx/* + */ /2 /// !=\n *3 // ##\n* ignored",
        &["/", "*"],
    );
}

#[test]
fn strings_and_macros_keep_their_own_operators() {
    assert_operators(
        r#""x==y"+`"a!=b"'==`*'&${v`i'}>=`min'/$scale"#,
        &["+", "==", "&", ">=", "/"],
    );
}
