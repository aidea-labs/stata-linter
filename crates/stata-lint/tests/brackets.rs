use stata_lint::{Severity, lint};

#[test]
fn literal_macro_text_can_store_unpaired_brackets() {
    let source = "local open (\nlocal close )\nglobal open [\n\
                  cap: qui loc 右括号 /* = */ ]\n\
                  noi glo opts /// note\r\n  [pw = weight\n\
                  #delimit ;\nloca part`i' sqrt(; glob close ]; globa text (];\n\
                  #delimit cr\ndi sqrt(9)";
    assert!(lint(source).is_empty());
}

#[test]
fn macro_expressions_prefixes_and_adjacent_commands_still_check_brackets() {
    for (source, code, bad) in [
        ("local x = sqrt(9", "ST003", '('),
        ("cap: qui glo x/* ( */=y[1)", "ST005", ')'),
        ("loc x`i' /// note\n = a[1", "ST003", '['),
        ("global x : display sqrt(9", "ST003", '('),
        ("local text [ `=sqrt(9' ]]", "ST003", '('),
        ("bys id (year]: loc text (", "ST005", ']'),
        ("#delimit ;\nlocal open (; di ];", "ST004", ']'),
        ("local close ]\ndi (", "ST003", '('),
        ("localize open (", "ST003", '('),
    ] {
        let issues = lint(source);
        assert_eq!(issues.len(), 1, "{source:?} {issues:?}");
        assert_eq!(issues[0].code, code, "{source:?}");
        assert_eq!(issues[0].offset, source.find(bad).unwrap(), "{source:?}");
    }
}

#[test]
fn unmatched_brackets_never_pair_across_commands() {
    let source = "di 中文 (x[1\r\ndi ])\n#delimit ;\ndi [x; di ]; #delimit cr\ndi (y";
    let issues = lint(source);
    let actual: Vec<_> = issues.iter().map(|d| (d.code, d.offset)).collect();
    assert_eq!(
        actual,
        [
            ("ST003", source.find('(').unwrap()),
            ("ST003", source.find('[').unwrap()),
            ("ST004", source.find(']').unwrap()),
            ("ST004", source.find(')').unwrap()),
            ("ST003", source.rfind('[').unwrap()),
            ("ST004", source.rfind(']').unwrap()),
            ("ST003", source.rfind('(').unwrap()),
        ]
    );
    assert!(issues.iter().all(|d| d.severity == Severity::Error));
}

#[test]
fn wrong_closers_and_crossed_pairs_report_the_first_bad_token_once() {
    for (expression, bad, expected) in [
        ("f(1]", ']', ')'),
        ("x[1)", ')', ']'),
        ("f(x[1)]", ')', ']'),
        ("x[f(1])", ']', ')'),
        ("f(x[1)", ')', ']'),
        ("f(x[1))", ')', ']'),
        ("g(f(x[1) /* note */ ])", ')', ']'),
    ] {
        let source = format!("di 变量 {expression} + x[f(2)]");
        let issues = lint(&source);
        assert_eq!(issues.len(), 1, "{source:?} {issues:?}");
        let issue = &issues[0];
        assert_eq!(issue.severity, Severity::Error);
        assert_eq!(issue.code, "ST005");
        assert_eq!(issue.offset, source.find(bad).unwrap());
        assert!(issue.message.contains(bad));
        assert!(issue.message.contains(expected));
    }
}

#[test]
fn only_literal_stata_brackets_count_within_logical_commands() {
    let source = r#"* ( ] ///
    ] (
if (x[1]) {
    di f(`v`i''[1] /// [ )
        + ${v`i'}[g(/* ) /* ] */ */ 2)]) // ( ]
    di "([)" `"outer `"["' ]"'
}
mata: f(
python: print(]
mata
  x[
end
python:
  x]
end
#delimit ;
reg y x [pw=f(
    w[1])], vce(
    cluster id);
#delimit cr
"#;
    assert!(lint(source).is_empty());
}

#[test]
fn bracket_and_lexical_diagnostics_share_original_source_order() {
    let source = "di 变量 ( \"ignored ]\r\ndi f(x[1)] + y] + g( /* )";
    let actual: Vec<_> = lint(source)
        .iter()
        .map(|d| (d.offset, d.severity, d.code))
        .collect();
    assert_eq!(
        actual,
        [
            (source.find('(').unwrap(), Severity::Error, "ST003"),
            (source.find('"').unwrap(), Severity::Warning, "ST001"),
            (source.find(')').unwrap(), Severity::Error, "ST005"),
            (source.rfind(']').unwrap(), Severity::Error, "ST004"),
            (source.rfind('(').unwrap(), Severity::Error, "ST003"),
            (source.find("/*").unwrap(), Severity::Error, "ST002"),
        ]
    );
}
