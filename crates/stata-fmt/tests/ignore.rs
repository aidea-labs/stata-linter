use stata_fmt::{FormatError, IndentWidth, LintOptions, format_with_options};
use stata_lint::lint_with_options;

#[test]
fn disabled_edits_are_skipped_on_both_formatting_passes() {
    let mut options = LintOptions::new(IndentWidth::new(2).unwrap());
    let source = "if ok {\nkeep  if income>0\ngen  x  =y+1  \n}\n";
    options.ignore("ST017").unwrap();
    options.ignore("ST020").unwrap();
    let formatted = format_with_options(source, &options).unwrap();
    assert_eq!(formatted, "if ok {\n  keep if income>0\n  gen x  =y+1\n}\n");
    assert!(lint_with_options(&formatted, &options).is_empty());
    assert_eq!(
        format_with_options(&formatted, &options).unwrap(),
        formatted
    );
    assert_ne!(stata_fmt::format(source).unwrap(), formatted);
}

#[test]
fn hidden_errors_block_edits_but_hidden_warnings_allow_them() {
    let mut options = LintOptions::default();
    options.ignore("ST001").unwrap();
    let warning = "  di \"open";
    assert_eq!(format_with_options(warning, &options).unwrap(), "di \"open");
    let error = "  gen x=\"open";
    let Err(FormatError::Syntax(issues)) = format_with_options(error, &options) else {
        panic!("Expected an ignored syntax error to stop formatting");
    };
    assert!(issues.is_empty());
    let mixed = "  sample 5\n  gen x=\"open\ndi ]";
    let Err(FormatError::Syntax(issues)) = format_with_options(mixed, &options) else {
        panic!("Expected visible diagnostics for mixed syntax errors");
    };
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0].code, "ST021");
    assert_eq!(issues[0].offset, 2);
    assert_eq!(issues[1].code, "ST004");
    assert_eq!(issues[1].offset, mixed.len() - 1);
}
