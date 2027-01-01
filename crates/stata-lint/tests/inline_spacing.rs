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
        if issue.code == "ST016" {
            let actual = &source[span.start..span.end];
            assert!(!actual.is_empty() && actual != " ");
            assert!(actual.bytes().all(|b| matches!(b, b' ' | b'\t')));
            assert_eq!(edit.replacement, " ");
        }
        fixed.replace_range(span.start..span.end, &edit.replacement);
        next = span.start;
    }
    assert_eq!(fixed, expected);
    assert!(lint_with_style(&fixed).is_empty(), "{fixed:?}");
}

#[test]
fn existing_spaces_and_tabs_combine_with_operator_edits() {
    check_edits(
        "set   more off\nby\t组:   quietly  reg  变量 \t x  if y==1\n\
         gen  double   price_k=price/  1000\ndi  %9.2f   r(mean)\n\
         scatter  price mpg, mcolor(red)   msymbol(Oh)   title(Car  (US)  prices)   note(a  b)",
        "set more off\nby 组: quietly reg 变量 x if y == 1\n\
         gen double price_k = price / 1000\ndi %9.2f r(mean)\n\
         scatter price mpg, mcolor(red) msymbol(Oh) title(Car  (US)  prices) note(a  b)",
    );
}

#[test]
fn original_byte_ranges_are_disjoint_from_indentation_and_comma_edits() {
    for newline in ["\r", "\n", "\r\n"] {
        let source =
            format!("  reg  变量\tx    /// note    here{newline}\ty   ,  ///{newline}robust");
        let expected = format!("reg 变量 x /// note    here{newline}    y, ///{newline}    robust");
        let findings = lint_with_style(&source);
        let codes: Vec<_> = findings.iter().map(|f| f.diagnostic.code).collect();
        assert_eq!(
            codes,
            [
                "ST013", "ST016", "ST016", "ST016", "ST014", "ST015", "ST015", "ST014"
            ]
        );
        let gaps: Vec<_> = findings[1..4]
            .iter()
            .map(|f| {
                let span = f.edit.as_ref().unwrap().span;
                span.start..span.end
            })
            .collect();
        assert_eq!(gaps, [5..7, 13..14, 15..19]);
        check_edits(&source, &expected);
    }
}

#[test]
fn literal_values_and_comments_keep_their_contents() {
    check_edits(
        r#"*   a  b ///
reg  y  x
cap: loc   opts`i'  first   second  ///
third   fourth
glo name one  two
local  x =  1 +  2
label variable price    "car   price"
di  "a  b"   `"c   "d"  e"'    // aligned  comment
di  1  /*  a  b  */  +  2
foreach  var of local measures {
    sum   `var'
}"#,
        r#"*   a  b ///
reg  y  x
cap: loc opts`i' first   second  ///
third   fourth
glo name one  two
local x = 1 + 2
label variable price "car   price"
di "a  b" `"c   "d"  e"'    // aligned  comment
di 1  /*  a  b  */  + 2
foreach var of local measures {
    sum `var'
}"#,
    );
}

#[test]
fn input_rows_and_embedded_languages_stay_opaque_across_command_boundaries() {
    let source = "input  str20  name\nreg   y  x\nend\nqui  mata:  x  = 1\n\
                  python:\nprint(  1  )\nend\n#d ;\nreg  y;  list  x\n    if   y;\n\
                  di \"line  one\n  line   two\";\n#d cr";
    check_edits(
        source,
        "input str20 name\nreg   y  x\nend\nqui  mata:  x  = 1\n\
         python:\nprint(  1  )\nend\n#d ;\nreg y;  list x\n    if y;\n\
         di \"line  one\n  line   two\";\n#d cr",
    );
}

#[test]
fn the_gap_before_an_unclosed_display_string_is_editable() {
    let source = "di\t\"open";
    let findings = lint_with_style(source);
    assert_eq!(findings.len(), 2);
    assert_eq!(findings[0].diagnostic.code, "ST016");
    let edit = findings[0].edit.as_ref().unwrap();
    assert_eq!(edit.span.start..edit.span.end, 2..3);
    assert_eq!(edit.replacement, " ");
    assert_eq!(findings[1].diagnostic.code, "ST001");
    assert_eq!(findings[1].diagnostic.severity, Severity::Warning);
    assert!(findings[1].edit.is_none());
}

#[test]
fn only_modern_loop_names_allow_structured_spacing() {
    for name in [
        "forv",
        "forva",
        "forval",
        "forvalu",
        "forvalue",
        "forvalues",
    ] {
        check_edits(
            &format!("{name}  i =  1/2 {{\n}}"),
            &format!("{name} i = 1/2 {{\n}}"),
        );
    }
    for name in ["fore", "forea", "foreac"] {
        let source = format!("{name}  i of numlist  1 2 {{\n}}");
        check_edits(&source, &source);
    }
    for source in [
        "for num  1 2: display X",
        "for any a,b  c: display X",
        "foreach i in a,b  c {\n}",
    ] {
        check_edits(source, source);
    }
    check_edits("form  x  %9.0g", "form x %9.0g");
}

#[test]
fn ambiguous_text_non_ascii_whitespace_and_incomplete_commands_are_ignored() {
    for source in [
        "`cmd'  y   x",
        "qui foo`suffix'  y  x",
        "di `bad  a  b",
        "di `=1   +   2'",
        "di x//a   b",
        "di \t\u{a0}1",
        "notes: a   b",
        "char y[memo] a   b",
        "shell echo a  b",
        "winexec echo a  b",
        "return local a first   second",
        "ret loc a first   second",
        "version 18: local a first   second",
        "lab var x a   b",
        "lab var x `prefix' a   b",
        "fore v in a   b {\n}",
        "list x   // aligned   comment",
        "#d ;\nlist   x\n#d cr",
    ] {
        let findings = lint_with_style(source);
        assert!(
            findings.iter().all(|f| f.edit.is_none()),
            "{source:?}: {findings:?}"
        );
        assert_eq!(findings.len(), lint(source).len());
    }
}
