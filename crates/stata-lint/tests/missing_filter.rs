use stata_lint::{Severity, lint, lint_with_style};

fn warnings(source: &str) -> Vec<usize> {
    lint_with_style(source)
        .into_iter()
        .filter(|f| f.diagnostic.code == "ST020")
        .map(|f| {
            assert_eq!(f.diagnostic.severity, Severity::Warning);
            assert!(f.diagnostic.message.contains("missing"));
            assert!(f.edit.is_none());
            f.diagnostic.offset
        })
        .collect()
}

#[test]
fn flags_the_comparison_in_either_direction_at_its_original_byte_offset() {
    for (source, operator) in [
        ("keep if income > 0", ">"),
        ("drop if income>=-1.2e-3", ">="),
        (
            "cap bysort 组 (year): qui reg y x if .5 < 收入 in 1/10 [aw=w], robust",
            "<",
        ),
        ("replace y = 0 if ((+10 <= price))", "<="),
        ("count if x /* note */ ///\r\n    >= 3", ">="),
        ("gen byte flag = x > 1 if age >= 18", ">="),
    ] {
        assert_eq!(
            warnings(source),
            [source.find(operator).unwrap()],
            "{source}"
        );
        assert!(lint(source).is_empty(), "{source}");
    }
}

#[test]
fn guards_work_in_either_order_only_for_the_same_variable_in_the_same_filter() {
    for condition in [
        "x > 0 & x < .",
        ". > x & 0 <= x",
        "x >= 0 & !missing(x)",
        "!missing(y, x) & (x > 0 & y >= 2)",
        "~mi(x) & x > 0",
        "x < 10 & x > -1",
        "((0 < x) & (x <= .5))",
        "2e3 >= x & 3 <= x",
        "x > 0 & x == 1",
    ] {
        let source = format!("keep if {condition}");
        assert!(warnings(&source).is_empty(), "{source}");
    }
    let source = "#delimit ;\nkeep if x < .; list if x > 1 & y >= 2 & !missing(y);\ncount if 1 <= y & y < . & X < . & x\n>= 3;\n#delimit cr";
    assert_eq!(
        warnings(source),
        [source.find("> 1").unwrap(), source.find(">= 3").unwrap()]
    );
}

#[test]
fn unrelated_conditions_and_partial_missing_checks_do_not_mask_risky_filters() {
    for condition in [
        "x > 1 & !missing(y)",
        "x > 1 & y <= 100",
        "x > 1 & x != .",
        "x > 1 & x <= .",
        "x > 1 & x < .a",
        "x > 1 & group == \"x < .\"",
        "x > 1 /* & x < . */",
    ] {
        let source = format!("keep if {condition}");
        assert_eq!(warnings(&source), [source.find('>').unwrap()], "{source}");
    }
    let source = "count if x > 0 & 10 <= y";
    assert_eq!(
        warnings(source),
        [source.find('>').unwrap(), source.find('<').unwrap()]
    );
}

#[test]
fn skips_non_sample_contexts_and_uncertain_expressions() {
    for source in [
        "if x > 0 {\n    count\n}",
        "qui if _rc == 0 list if x > 0",
        "while x >= 1 {\n}",
        "gen flag = income > 0",
        "assert income > 0",
        "local example keep if x > 0",
        "version 18: local example keep if x > 0",
        "return local example keep if x > 0",
        "label var x keep if x > 0",
        "display \"keep if x > 0\"",
        "di if x > 0",
        "scatter y x, title(keep if x > 0)",
        "* if x > 0\n// keep if y >= 0\n/* count if 0 < z */",
        "input str30 s\nkeep if x > 0\nend",
        "mata: keep if x > 0\npython:\nkeep if x > 0\nend",
        "keep if x <= 0",
        "keep if 0 >= x",
        "keep if x >= .",
        "keep if .a < x",
        "keep if x > \"0\"",
        "keep if x > y",
        "keep if x > `limit'",
        "keep if $name > 0",
        "keep if L.x > 0",
        "keep if x[_n] > 0",
        "keep if _n > 5",
        "keep if _N >= 5",
        "keep if abs(x) > 0",
        "keep if !(x > 0)",
        "keep if x > 0 | !missing(x)",
        "keep if x > 0 + y",
        "keep if x > 0 &",
        "keep if x > 0)",
    ] {
        assert!(warnings(source).is_empty(), "{source}");
    }
}
