use stata_lint::{IndentWidth, LintOptions, lint_with_indent_width, lint_with_options};

#[test]
fn accepts_exact_rule_codes_and_rejects_unknown_codes_without_changing_options() {
    let mut options = LintOptions::default();
    for number in 1..=22 {
        let code = format!("ST{number:03}");
        assert!(!options.is_ignored(&code));
        options.ignore(&code).unwrap();
        assert!(options.is_ignored(&code));
    }
    let original = options.clone();
    options.ignore("ST017").unwrap();
    for code in ["ST000", "ST999", "st017", "ST17", "ST017 ", "ST*", ""] {
        assert!(options.ignore(code).is_err());
    }
    assert_eq!(options, original);
}

#[test]
fn only_ignored_findings_and_their_edits_are_removed() {
    let source = "if ok {\nkeep  if income>0  \n}\nsample 5\n";
    let width = IndentWidth::new(2).unwrap();
    let mut options = LintOptions::new(width);
    options.ignore("ST017").unwrap();
    options.ignore("ST020").unwrap();
    let expected = lint_with_indent_width(source, width);
    let expected = expected
        .iter()
        .filter(|f| !matches!(f.diagnostic.code, "ST017" | "ST020"));
    let actual = lint_with_options(source, &options);
    assert_eq!(actual.len(), 4);
    for (expected, actual) in expected.zip(actual) {
        assert_eq!(actual.diagnostic.code, expected.diagnostic.code);
        assert_eq!(actual.diagnostic.offset, expected.diagnostic.offset);
        assert_eq!(actual.edit, expected.edit);
    }
}
