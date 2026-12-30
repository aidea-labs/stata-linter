use stata_lint::{
    IndentWidth, LineLength, LintOptions, Severity, lint, lint_with_indent_width,
    lint_with_options, lint_with_style,
};

fn limit(columns: usize) -> LintOptions {
    let mut options = LintOptions::default();
    options.line_length = LineLength::new(columns).unwrap();
    options
}

fn offsets(source: &str, options: &LintOptions) -> Vec<usize> {
    lint_with_options(source, options)
        .into_iter()
        .filter(|f| f.diagnostic.code == "ST024")
        .map(|f| {
            assert_eq!(f.diagnostic.severity, Severity::Style);
            assert!(f.edit.is_none());
            f.diagnostic.offset
        })
        .collect()
}

#[test]
fn default_limit_counts_characters_per_physical_line_and_preserves_syntax_only_checks() {
    assert_eq!(LintOptions::default().line_length.get(), 80);
    assert!(LineLength::new(0).is_none());
    assert_eq!(LineLength::new(usize::MAX).unwrap().get(), usize::MAX);
    let line = format!("// {}", "中".repeat(76));
    let source = format!("{line}\r\n{line}a\r{line}a🙂\n{line}ab");
    assert!(lint(&source).is_empty());
    for issues in [
        lint_with_style(&source),
        lint_with_indent_width(&source, IndentWidth::new(2).unwrap()),
    ] {
        assert_eq!(issues.len(), 2);
        for (finding, ch) in issues.iter().zip(['🙂', 'b']) {
            assert_eq!(finding.diagnostic.code, "ST024");
            assert_eq!(finding.diagnostic.offset, source.find(ch).unwrap());
            assert!(
                finding
                    .diagnostic
                    .message
                    .contains("81 columns, limit 80, 1 over")
            );
            assert!(finding.edit.is_none());
        }
    }
    let mut options = limit(81);
    assert!(lint_with_options(&source, &options).is_empty());
    options.line_length = LineLength::new(1).unwrap();
    options.ignore("ST024").unwrap();
    assert!(lint_with_options(&source, &options).is_empty());
}

#[test]
fn only_enabled_safe_whitespace_edits_affect_the_width_and_original_offset() {
    let mut options = limit(8);
    let source = "  reg   y x    \r\n  gen   价=变量 \rreg y,xy\n";
    assert_eq!(
        offsets(source, &options),
        [source.find('变').unwrap(), source.rfind('y').unwrap()]
    );
    options.ignore("ST017").unwrap();
    options.ignore("ST015").unwrap();
    assert!(offsets(source, &options).is_empty());
    options.ignore("ST016").unwrap();
    assert_eq!(offsets("reg   y x", &options), [8]);
    // A newly inserted gap maps to the original boundary.
    assert_eq!(offsets("gen x=1", &limit(5)), [5]);
    // The ado can consume its argument verbatim, so the gap counts in full.
    assert_eq!(offsets("myado   x", &limit(8)), [8]);
}

#[test]
fn nested_indentation_continuations_and_comments_contribute_to_the_width() {
    let source = "if ok {\nif ok {\nreg y ///\nlongx\n}\n}\nlist x // comment";
    assert_eq!(
        offsets(source, &limit(16)),
        [
            source.find("///").unwrap() + 2,
            source.find('x').unwrap(),
            source.len() - 1
        ]
    );
    let mut options = limit(16);
    options.indent_width = IndentWidth::new(2).unwrap();
    assert_eq!(offsets(source, &options), [source.len() - 1]);
}

#[test]
fn tabs_advance_to_the_next_indent_stop_even_at_an_exact_multiple() {
    let source = "*a\t\r*a\t中\n*abc\t";
    assert_eq!(
        offsets(source, &limit(4)),
        [source.find('中').unwrap(), source.len() - 1]
    );
    let mut options = limit(4);
    options.indent_width = IndentWidth::new(3).unwrap();
    assert_eq!(offsets(source, &options), [source.len() - 1]);
}

#[test]
fn strings_and_comments_are_measured_even_when_their_contents_cannot_be_edited() {
    let source = "di \"12345\"\n/* short\n12345678X\r*/\r\n#d ;\ndi \"abc\n12345678Y\";\n#d cr";
    assert_eq!(
        offsets(source, &limit(8)),
        ['5', 'X', 'Y'].map(|ch| source.find(ch).unwrap())
    );
}

#[test]
fn format_locks_and_opaque_lines_are_exempt_but_stata_input_headers_are_checked() {
    let source = concat!(
        "// fmt: off\r\nlist abcdefgh\r// fmt: on\n",
        "quietly mata: x = 12345678\npython: print('abc')\n",
        "mata:\nx = 12345678\nend\npython:\nprint('abcdefgh')\nend\n",
        "input str20 text\n123456789\nend\n",
        "list abcQ\n// fmt: off\nlist abcdefgh"
    );
    assert_eq!(
        offsets(source, &limit(8)),
        [source.find("str20").unwrap() + 2, source.find('Q').unwrap()]
    );
    for embedded in ["mata:", "python:", "input x"] {
        assert!(offsets(&format!("{embedded}\n123456789"), &limit(8)).is_empty());
    }
}
