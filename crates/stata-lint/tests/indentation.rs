use stata_lint::{IndentWidth, Severity, lint, lint_with_indent_width, lint_with_style};

#[test]
fn explicit_widths_apply_to_both_rules_without_changing_the_default() {
    assert_eq!(IndentWidth::default().get(), 4);
    for invalid in [0, 17, usize::MAX] {
        assert!(IndentWidth::new(invalid).is_none());
    }
    let source = "if ok {\nlist ///\nx\n}";
    for spaces in 1..=16 {
        let width = IndentWidth::new(spaces).unwrap();
        let findings = lint_with_indent_width(source, width);
        assert_eq!(findings.len(), 2);
        let unit = if spaces == 1 { "space" } else { "spaces" };
        for (index, code) in ["ST013", "ST014"].into_iter().enumerate() {
            let finding = &findings[index];
            assert_eq!(finding.diagnostic.code, code);
            assert!(
                finding
                    .diagnostic
                    .message
                    .contains(&format!("use {spaces} {unit} "))
            );
            assert_eq!(
                finding.edit.as_ref().unwrap().replacement,
                " ".repeat((index + 1) * spaces)
            );
        }
    }
    assert!(lint_with_style("if ok {\n    list ///\n        x\n}").is_empty());
}

// Apply the suggestions only to a test copy, using byte offsets in the input.
fn check_edits(source: &str, expected: &str) {
    let mut result = source.to_owned();
    let mut next = source.len();
    for finding in lint_with_style(source).into_iter().rev() {
        let issue = finding.diagnostic;
        assert_eq!(issue.severity, Severity::Style, "{issue:?}");
        assert!(matches!(issue.code, "ST013" | "ST014" | "ST018"));
        let edit = finding.edit.unwrap();
        let span = edit.span;
        assert_eq!(issue.offset, span.start);
        assert!(span.end <= next);
        assert!(
            source[span.start..span.end]
                .bytes()
                .all(|b| matches!(b, b' ' | b'\t'))
        );
        assert!(edit.replacement.bytes().all(|b| b == b' '));
        result.replace_range(span.start..span.end, &edit.replacement);
        next = span.start;
    }
    assert_eq!(result, expected);
    assert!(lint_with_style(&result).is_empty());
}

#[test]
fn nested_programs_loops_and_sibling_branches_align_with_their_closers() {
    let source = " \tcap program define 估计\nforeach x in a b {\n  if ok {\ncount\n\t} else {\n\
                  while ok {\n  list\n }\n}\n\t  }\n    end\n  clear";
    let expected = "cap program define 估计
    foreach x in a b {
        if ok {
            count
        } else {
            while ok {
                list
            }
        }
    }
end
clear";
    assert!(lint(source).is_empty());
    for newline in ["\n", "\r", "\r\n"] {
        check_edits(
            &source.replace('\n', newline),
            &expected.replace('\n', newline),
        );
    }
}

#[test]
fn command_prefixes_tabs_and_missing_indents_use_exact_original_byte_ranges() {
    let source = "  qui {\r\n \t  cap: di 变量\r\nlist\r\n}";
    let findings = lint_with_style(source);
    let edits: Vec<_> = findings
        .iter()
        .map(|f| {
            assert_eq!(f.diagnostic.code, "ST013");
            let edit = f.edit.as_ref().unwrap();
            (edit.span.start..edit.span.end, edit.replacement.as_str())
        })
        .collect();
    let list = source.find("list").unwrap();
    assert_eq!(edits, [(0..2, ""), (9..13, "    "), (list..list, "    ")]);
    check_edits(source, "qui {\r\n    cap: di 变量\r\n    list\r\n}");
}

#[test]
fn only_the_first_command_on_a_physical_line_is_checked() {
    let source = "#delimit ;\n  if x {;  count;  list;\nregress y\n x;  clear;\n  }; count;\n#delimit cr\n  di ///\n\t  1";
    let expected = "#delimit ;\nif x {;  count;  list;\n    regress y\n        x;  clear;\n}; count;\n#delimit cr\ndi ///\n    1";
    check_edits(source, expected);
}

#[test]
fn continuations_after_a_shared_first_line_use_their_own_depth() {
    let source = "#d ;\nif ok {;  list 变量 ///\n\tx;  regress y\n z\n;\n};";
    let expected = "#d ;\nif ok {;  list 变量 ///\n        x;  regress y\n        z\n    ;\n};";
    let issues = lint_with_style(source);
    assert_eq!(issues.len(), 3);
    assert!(issues.iter().all(|f| f.diagnostic.code == "ST014"));
    check_edits(source, expected);
}

#[test]
fn standalone_comments_follow_the_scope_between_commands() {
    let source = concat!(
        "\t// 顶部  \t\nprogram define demo\n* before\n    if ok {\n",
        "  /* 第一行\n\t/* nested */\n   */\n    } else {\n",
        "\t// } end\n    }\n  * after\nend\n   /* done */",
    );
    let expected = concat!(
        "// 顶部  \t\nprogram define demo\n    * before\n    if ok {\n",
        "        /* 第一行\n\t/* nested */\n   */\n    } else {\n",
        "        // } end\n    }\n    * after\nend\n/* done */",
    );
    for newline in ["\n", "\r", "\r\n"] {
        check_edits(
            &source.replace('\n', newline),
            &expected.replace('\n', newline),
        );
    }
    check_edits(
        "  * one\n\t// two\n  /* three */",
        "* one\n// two\n/* three */",
    );
    check_edits(
        "#d ;\nif ok {;\n* note;\n// note\n/* note */\n};",
        "#d ;\nif ok {;\n    * note;\n    // note\n    /* note */\n};",
    );
}

#[test]
fn comments_in_continuations_opaque_regions_and_locked_lines_stay_put() {
    let source = concat!(
        "if ok {\n  * note /// explanation\n* continued ///\n  more\n",
        "* start ///\n* last\n  /* note */ list\n  /* block\n */ list\n",
        "    list x   // tail\n    di 1 ///\n  /* note */ + 2\n",
        "    input str10 x\n* row\n// row\n/* row */\nend\n",
        "mata:\n // comment\nend\npython:\n  * text\nend\n",
        "\t// fmt: off\n  // retained\n* retained\n/* retained */\n // fmt: on\n",
        "* \"quoted /// text\"\n* file:///tmp\n* text // ///\n}",
    );
    let expected = source
        .replace("\n* \"quoted", "\n    * \"quoted")
        .replace("\n* file", "\n    * file")
        .replace("\n* text", "\n    * text");
    check_edits(source, &expected);
}

#[test]
fn comments_at_uncertain_depth_or_after_incomplete_commands_have_no_edits() {
    for source in [
        "if ok {\n  // uncertain",
        "program define demo\n  * uncertain",
        "  /* uncertain */\n}",
        "list x ///\n  // no continuation",
        "#d ;\nlist x\n  /* missing terminator */",
        "  /* incomplete",
    ] {
        let findings = lint_with_style(source);
        assert!(
            findings.iter().all(|f| f.edit.is_none()),
            "{source:?}: {findings:?}"
        );
        assert!(!lint(source).is_empty());
    }
}

#[test]
fn protected_and_ambiguous_lines_are_left_alone() {
    let source = r#"if ok {
  * ignored ///
continued
  // standalone
/* comment
   count
*/  list
  /* note */ clear
  `cmd' arg
  qui `cmd' arg
  foo`suffix' arg
 "quoted text"
  cap mata: f()
  python: print("}")
  mata:
       x = 1
 end
  quietly python:
if x:
    print("}")
 end
    display "{" /// comment
   "more"
}
#delimit ;
di "first
   if x {;
     count
last";
#delimit cr"#;
    // The whitespace before a quoted argument is outside the string.
    let expected = source
        .replace("  // standalone", "    // standalone")
        .replace("   \"more\"", "        \"more\"");
    check_edits(source, &expected);
}

#[test]
fn continuations_use_the_expected_command_depth_once_per_line() {
    let source = "program define 估计\n    if ok {\n \tregress 变量 /// note\nx ///\n\t  y, ///\n            vce(robust)\n    }\nend";
    let expected = "program define 估计
    if ok {
        regress 变量 /// note
            x ///
            y, ///
            vce(robust)
    }
end";
    for newline in ["\n", "\r\n", "\r"] {
        let source = source.replace('\n', newline);
        let first = source.find(" \tregress").unwrap();
        let x = source.find("x ///").unwrap();
        let y = source.find("\t  y").unwrap();
        let findings = lint_with_style(&source);
        let edits: Vec<_> = findings
            .iter()
            .map(|f| {
                let edit = f.edit.as_ref().unwrap();
                (
                    f.diagnostic.code,
                    edit.span.start..edit.span.end,
                    edit.replacement.as_str(),
                )
            })
            .collect();
        assert_eq!(
            edits,
            [
                ("ST013", first..first + 2, "        "),
                ("ST014", x..x, "            "),
                ("ST014", y..y + 3, "            "),
            ]
        );
        assert!(lint(&source).is_empty());
        check_edits(&source, &expected.replace('\n', newline));
    }
}

#[test]
fn plot_layers_and_graph_options_follow_their_parentheses() {
    let source = r#"twoway /// (
(scatter y x, /// )
mcolor(navy) /* ( */ ///
msymbol(Oh)) ///
(lfit y x, ///
lcolor(black)), ///
legend(order(1 "未结束 (" 2 "Fit") ///
rows(1) ///
position(6)) ///
title(First ///
  keep   this text) ///
name(g, replace)"#;
    let expected = r#"twoway /// (
    (scatter y x, /// )
        mcolor(navy) /* ( */ ///
        msymbol(Oh)) ///
    (lfit y x, ///
        lcolor(black)), ///
    legend(order(1 "未结束 (" 2 "Fit") ///
        rows(1) ///
        position(6)) ///
    title(First ///
  keep   this text) ///
    name(g, replace)"#;
    for newline in ["\n", "\r\n", "\r"] {
        check_edits(
            &source.replace('\n', newline),
            &expected.replace('\n', newline),
        );
    }
}

#[test]
fn semicolon_plots_align_closing_parentheses_and_ignore_comment_lines() {
    let source = r#"#delimit ;
if ok {;
qui graph twoway (scatter y x,
  // ) (
mcolor(navy)
)
(lfit y x),
legend(
order(
1 "Data"
2 "Fit"
)
   /* ) */
rows(1)
)
name(g, replace)
  ;
};"#;
    let expected = r#"#delimit ;
if ok {;
    qui graph twoway (scatter y x,
  // ) (
            mcolor(navy)
        )
        (lfit y x),
        legend(
            order(
                1 "Data"
                2 "Fit"
            )
   /* ) */
            rows(1)
        )
        name(g, replace)
    ;
};"#;
    check_edits(source, expected);
}

#[test]
fn nested_indentation_is_limited_to_plot_commands() {
    check_edits("sca x = (1 + ///\n2)", "sca x = (1 + ///\n    2)");
    for command in [
        "two (sca y x)",
        "gr twow (scatt y x)",
        "tw (scatter y x)",
        "gr tw (line y x)",
        "scatter y x",
        "line y x",
        "marginsplot",
    ] {
        let source = format!("{command}, legend(order(1) ///\nrows(1))");
        check_edits(&source, &source.replace("\nrows", "\n        rows"));
    }
    check_edits(
        "reg y x, vce( ///\ncluster id)",
        "reg y x, vce( ///\n    cluster id)",
    );
}

#[test]
fn semicolon_commands_align_terminators_and_skip_comment_lines() {
    let source = "#d ;\nif ok {;\n    regress y ///\n \n  // note\n /* ;\n ignored */\n\tx,\n robust\n ; // done\n};\nlist\nx\n   ;\n#d cr\ndi 1 ///\n * 2";
    let expected = "#d ;\nif ok {;\n    regress y ///\n\n  // note\n /* ;\n ignored */\n        x,\n        robust\n    ; // done\n};\nlist\n    x\n;\n#d cr\ndi 1 ///\n    * 2";
    for newline in ["\n", "\r\n", "\r"] {
        let source = source.replace('\n', newline);
        let findings = lint_with_style(&source);
        let codes: Vec<_> = findings.iter().map(|f| f.diagnostic.code).collect();
        assert_eq!(
            codes,
            [
                "ST018", "ST014", "ST014", "ST014", "ST014", "ST014", "ST014"
            ]
        );
        check_edits(&source, &expected.replace('\n', newline));
    }
}

#[test]
fn ambiguous_or_opaque_continuations_get_no_edits() {
    for source in [
        "local text part ///\n  literal",
        "qui `cmd' ///\n  arg",
        "di 1 ///\n  ///\n    + 2",
        "di 1 ///\n  /* note */ + 2",
        "di 1 ///\n\u{a0}+ 2",
        "cap ///\n  mata: f()",
        "quietly ///\n  python:\nif x:\n   print(1)\nend",
        "#delimit ;\ndi `\"outer\n   ; ///\n inner\"';",
        "#delimit ;\nlist x\n  ; clear;",
        "#delimit ;\nlist x\n  y\n#delimit cr",
        "program open\nreg y ///\nx",
        "di 1 ///\n  \"open",
    ] {
        let findings = lint_with_style(source);
        assert!(
            findings.iter().all(|f| f.edit.is_none()),
            "{source:?}: {findings:?}"
        );
        assert_eq!(findings.len(), lint(source).len());
    }
}

#[test]
fn syntax_diagnostics_survive_and_unknown_nesting_does_not_prompt_edits() {
    let source = "  clear\n  }\n  display \"oops\nprogram open\n  list";
    let findings = lint_with_style(source);
    let codes: Vec<_> = findings.iter().map(|f| f.diagnostic.code).collect();
    assert_eq!(codes, ["ST013", "ST007", "ST013", "ST001", "ST008"]);
    let syntax: Vec<_> = findings
        .iter()
        .filter(|f| f.edit.is_none())
        .map(|f| (f.diagnostic.code, f.diagnostic.offset))
        .collect();
    let original: Vec<_> = lint(source).iter().map(|d| (d.code, d.offset)).collect();
    assert_eq!(syntax, original);
}
