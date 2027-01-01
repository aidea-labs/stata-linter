use stata_lint::{Severity, lint, lint_with_style};

fn check_edits(source: &str, expected: &str) {
    assert!(lint(source).is_empty(), "{source:?}");
    let mut fixed = source.to_owned();
    let mut next = source.len();
    for finding in lint_with_style(source).into_iter().rev() {
        let issue = finding.diagnostic;
        assert_eq!(issue.severity, Severity::Style);
        let edit = finding.edit.unwrap();
        let span = edit.span;
        assert_eq!(issue.offset, span.start);
        assert!(span.end <= next && span.start < next, "{issue:?}");
        assert!(
            source[span.start..span.end]
                .bytes()
                .all(|b| matches!(b, b' ' | b'\t'))
        );
        if issue.code == "ST015" {
            assert!(matches!(edit.replacement.as_str(), "" | " "));
        }
        fixed.replace_range(span.start..span.end, &edit.replacement);
        next = span.start;
    }
    assert_eq!(fixed, expected);
    assert!(lint_with_style(&fixed).is_empty(), "{fixed:?}");
}

#[test]
fn each_gap_gets_one_edit_in_original_byte_order() {
    let source = "reg 变量 \t,robust\r\ndi f(x,\t 2)";
    let findings = lint_with_style(source);
    let edits: Vec<_> = findings
        .iter()
        .map(|finding| {
            assert_eq!(finding.diagnostic.code, "ST015");
            let edit = finding.edit.as_ref().unwrap();
            (edit.span.start..edit.span.end, edit.replacement.as_str())
        })
        .collect();
    assert_eq!(edits, [(10..12, ""), (13..13, " "), (28..30, " ")]);
    check_edits(source, "reg 变量, robust\r\ndi f(x, 2)");
}

#[test]
fn prefixes_options_expressions_and_subscripts_share_the_rule() {
    check_edits(
        r#"by id ,sort: qui reg y `x' ,vce(cluster id)
local z = cond(inlist(x ,1,2) ,-.1,M[1,$i])
global y = f("a,b" ,`"c,d"',.a)
margins,at(x=(1(2)5) y=cond(x,1,  2))"#,
        r#"by id, sort: qui reg y `x', vce(cluster id)
local z = cond(inlist(x, 1, 2), -.1, M[1, $i])
global y = f("a,b", `"c,d"', .a)
margins, at(x=(1(2)5) y=cond(x, 1, 2))"#,
    );
}

#[test]
fn graph_continuations_and_semicolons_keep_indentation_edits_separate() {
    let source = "twoway ///\n(scatter y x ,mcolor(red)) ///\n\t(lfit y x,lcolor(blue)) ,   /// note,x\n name(g,replace)\n\
                  tw scatter y x,ms(o) || lfit y x ||,legend(off)\n\
                  #d ;\nplot ,\nname(g,replace); sum x\n  ,detail;\n#d cr";
    let expected = "twoway ///
    (scatter y x, mcolor(red)) ///
    (lfit y x, lcolor(blue)), /// note,x
    name(g, replace)
tw scatter y x, ms(o) || lfit y x ||, legend(off)
#d ;
plot,
    name(g, replace); sum x
    , detail;
#d cr";
    for newline in ["\r", "\n", "\r\n"] {
        check_edits(
            &source.replace('\n', newline),
            &expected.replace('\n', newline),
        );
    }
}

#[test]
fn comments_macro_text_embedded_code_and_literal_data_are_opaque() {
    let source = r#"* ignore,me ///
and,this
di "a,b" `"c,d"' /* x,y */ // note,here
cap: qui loc opts`i' title(x,y) ,   z
glo labels a,b ///
c,d
`cmd' a,b
python: print(1,2)
qui mata:
x = f(1,2)
end
foreach v in a,b c,d {
    di "`v'"
}
input str20 text
a,b
end
sum x ,detail"#;
    check_edits(source, &source.replace("x ,detail", "x, detail"));
}

#[test]
fn input_rows_do_not_affect_edits_or_the_surrounding_program() {
    let rows = "\t北京,上海\r\n  end 2\r\"end\"\nprogram fake\n}\r\nif x {\r\n\
                #delimit ;\n  未闭合 /*\n  最后,一行 ///\r\n\tend // done\n";
    for keyword in ["inp", "inpu", "input"] {
        let source = format!(
            "program real\n    if ok {{\r  qui {keyword} str20 城市 ///\r\n 数值 ,automatic\n\
             {rows}reg y,robust\r\n    }}\nend\n  clear"
        );
        let expected = format!(
            "program real\n    if ok {{\r        qui {keyword} str20 城市 ///\r\n            数值, automatic\n\
             {rows}        reg y, robust\r\n    }}\nend\nclear"
        );
        check_edits(&source, &expected);
    }
}

#[test]
fn semicolon_input_keeps_header_edits_separate_from_observations() {
    check_edits(
        "#d ;\n  input str12 城市\n 数量 ,automatic\n  ;\r\n  城市,数据\n end;\n  reg x,detail;",
        "#d ;\ninput str12 城市\n    数量, automatic\n;\r\n  城市,数据\n end;\nreg x, detail;",
    );
}

#[test]
fn missing_input_end_protects_all_remaining_rows() {
    let source = "  input str20 变量\r\n  北京,上海\r  list y ///\n\treg x,y\n  }\n\"open";
    check_edits(source, source.trim_start());
}

#[test]
fn ambiguous_and_non_code_gaps_are_preserved() {
    for source in [
        "di %9,2f x %-12,0gc y",
        "di %`width',2f x",
        "format date %tdMonth_DD,_CCYY",
        "tab x, format(%9,0g)",
        "list x,   // aligned",
        "list x,/* a,b */detail",
        "list x,///foo,bar",
        "list x,",
        "di f(a,,b)",
        "di f(a, ,b)",
        "di f(a,)",
        "list x,\u{a0}detail",
        "#d ;\nlist x,; list y,\n    detail;",
        "#d ;\nlist x,detail\n#d cr",
        "di `bad,x",
        "char y[memo] x,y",
        "notes: x,y",
        "shell echo x,y",
        "fore v in a,b {\n}",
        "python:\nprint(1,2)\nend",
        "cap mata: f(1,2)",
        "#d ;\ndi \"x,\ny\"; loc x a,b; glo z c,d;",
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
fn simulation_prefix_and_inner_command_keep_their_comma_edits() {
    check_edits(
        "simulate mean=r(mean),reps(2): summarize mpg,detail",
        "simulate mean=r(mean), reps(2): summarize mpg, detail",
    );
}
