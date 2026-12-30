use stata_lint::{LintOptions, Severity, lint, lint_with_options, lint_with_style};

#[test]
fn only_exact_standalone_stata_comments_toggle_formatting() {
    for text in [
        "di \"// fmt: off\"",
        "list x // fmt: off",
        "/* note */ // fmt: off",
        "// fmt: off please",
        "* // fmt: off",
        "* more ///\n// fmt: off",
        "/* outer\n// fmt: off\n*/",
        "#d ;\ndi \"text\n// fmt: off\nmore\";\n#d cr",
        "#d ;\ndi `\"text\n// fmt: off\nmore\"';\n#d cr",
        "input str20 x\n// fmt: off\nend",
        "mata:\n// fmt: off\nend",
        "python:\n// fmt: off\nend",
    ] {
        let source = format!("{text}\nlist  x");
        let findings = lint_with_style(&source);
        assert_eq!(findings.len(), 1, "{source:?}: {findings:?}");
        assert_eq!(findings[0].diagnostic.code, "ST016", "{source:?}");
        assert_eq!(findings[0].diagnostic.offset, source.rfind("  x").unwrap());
    }
}

#[test]
fn syntax_and_analysis_continue_across_locked_lines() {
    let source = concat!(
        "// fmt: off\n  keep  if 收入>0\n  sample  5\n  di  `x'\n",
        "  di  ]\n  set  seed 1\n// fmt: on\nlocal x 1\nsample 5\n"
    );
    let issues = lint_with_style(source);
    let codes: Vec<_> = issues.iter().map(|f| f.diagnostic.code).collect();
    assert_eq!(codes, ["ST020", "ST021", "ST022", "ST004"]);
    assert!(issues.iter().all(|f| f.edit.is_none()));
    assert_eq!(lint(source).len(), 1);
    assert_eq!(issues[3].diagnostic.offset, source.find(']').unwrap());
}

#[test]
fn unmatched_markers_warn_at_the_slashes_and_ignoring_them_keeps_the_lock() {
    let source = "\t// fmt: on \r\nlist  变量\r  // fmt: off\n  list  x  ";
    let issues = lint_with_style(source);
    assert_eq!(issues.len(), 3);
    for (i, marker) in [(0, "// fmt: on"), (2, "// fmt: off")] {
        let issue = &issues[i];
        assert_eq!(issue.diagnostic.code, "ST023");
        assert_eq!(issue.diagnostic.severity, Severity::Warning);
        assert_eq!(issue.diagnostic.offset, source.find(marker).unwrap());
        assert!(issue.edit.is_none());
    }
    assert!(lint(source).is_empty());
    let mut options = LintOptions::default();
    options.ignore("ST023").unwrap();
    let remaining = lint_with_options(source, &options);
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].diagnostic.code, "ST016");
    assert_eq!(
        remaining[0].diagnostic.offset,
        source.find("  变量").unwrap()
    );
}
