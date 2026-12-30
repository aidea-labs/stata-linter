use stata_lint::{Severity, lint, lint_with_style};

fn check_edits(source: &str, expected: &str, removed: &[&str]) {
    let findings = lint_with_style(source);
    let runs: Vec<_> = findings
        .iter()
        .filter(|f| f.diagnostic.code == "ST019")
        .map(|f| {
            let edit = f.edit.as_ref().unwrap();
            assert_eq!(f.diagnostic.severity, Severity::Style);
            assert_eq!(f.diagnostic.offset, edit.span.start);
            assert!(edit.replacement.is_empty());
            &source[edit.span.start..edit.span.end]
        })
        .collect();
    assert_eq!(runs, removed, "{source:?}");

    let mut fixed = source.to_owned();
    let mut limit = source.len();
    for edit in findings.into_iter().rev().filter_map(|f| f.edit) {
        assert!(edit.span.end <= limit, "{edit:?}");
        fixed.replace_range(edit.span.start..edit.span.end, &edit.replacement);
        limit = edit.span.start;
    }
    assert_eq!(fixed, expected);
    assert!(lint_with_style(&fixed).iter().all(|f| f.edit.is_none()));
    let syntax = |s: &str| lint(s).into_iter().map(|d| d.code).collect::<Vec<_>>();
    assert_eq!(syntax(source), syntax(expected));
}

#[test]
fn extra_lines_include_their_whitespace_but_not_the_next_indent() {
    for nl in ["\n", "\r\n", "\r"] {
        let extra = format!(" \t{nl}{nl}\t{nl}");
        let source = format!("if 变量 {{{nl}    di 1 \t{nl} \t{nl}{extra}\tlist{nl}}}");
        let expected = format!("if 变量 {{{nl}    di 1{nl}{nl}    list{nl}}}");
        check_edits(&source, &expected, &[&extra]);
    }
    check_edits("di 变量\n\r\n\n\rcount", "di 变量\n\r\ncount", &["\n\r"]);
}

#[test]
fn runs_are_separated_by_comments_and_limited_to_command_gaps() {
    check_edits(
        "\n\nclear\n\n\n* note\n\n\n\n// note\n\nlist\n\n\n",
        "\n\nclear\n\n* note\n\n// note\n\nlist\n\n\n",
        &["\n", "\n\n"],
    );
    for source in [
        "",
        "\n\n\n",
        "clear\nlist",
        "clear\n\nlist",
        "clear\n\n\u{a0}\n\nlist",
    ] {
        check_edits(source, source, &[]);
    }
}

#[test]
fn multiline_tokens_and_command_contents_are_untouched() {
    for content in [
        "/* first\n\n \t\n/* nested */\n\n\nlast */",
        "input str10 x\n1\n\n \t\n2\nend",
        "mata:\nx = 1\n\n \t\ny = 2\nend",
        "python:\nx = 1\n\n \t\ny = 2\nend",
        "#d ;\ndi \"first\n\n \t\nlast\";\n#d cr",
        "#d ;\nlocal msg first\n\n \t\nlast;\n#d cr",
        "#d ;\nlist\n\n\n    x;\n#d cr",
    ] {
        check_edits(
            &format!("clear\n{content}\n\n\ncount"),
            &format!("clear\n{content}\n\ncount"),
            &["\n"],
        );
    }
    check_edits("#d ;\nlist;\n\n\ncount;", "#d ;\nlist;\n\ncount;", &["\n"]);
}

#[test]
fn a_blank_line_ending_a_continuation_is_preserved() {
    for prefix in ["di 1 ///\n\n", "di 1 ///\r \t\n", "clear\n* note ///\n\n"] {
        check_edits(
            &format!("{prefix}\n\nlist"),
            &format!("{prefix}list"),
            &["\n\n"],
        );
    }
}
