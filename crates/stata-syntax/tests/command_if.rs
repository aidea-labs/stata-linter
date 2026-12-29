use stata_syntax::{commands_from_tokens, lex};

fn qualifiers(source: &str) -> Vec<Option<&str>> {
    let tokens = lex(source);
    commands_from_tokens(&tokens)
        .iter()
        .map(|command| {
            command
                .if_qualifier(source, &tokens)
                .map(|span| &source[span.start..span.end])
        })
        .collect()
}

#[test]
fn sample_reports_the_generate_filter_only() {
    let source = include_str!("fixtures/dirty.do");
    let filters: Vec<_> = qualifiers(source).into_iter().flatten().collect();
    assert_eq!(filters, ["if !missing(rep78)"]);
}

#[test]
fn prefixes_nested_calls_and_internal_trivia_preserve_the_original_bytes() {
    let filter =
        "if /* in 3 */ inlist(省, \"a,b\", \"in\") /// note, if\r\n  & (x > f(1,2) | y==`min')";
    let source = format!(
        "cap: bysort 组 (year), sort: qui _估计 省 /* if fake */ {filter} /* tail */ , vce(cluster 组)"
    );
    assert_eq!(qualifiers(&source), [Some(filter)]);
}

#[test]
fn excludes_ranges_weights_and_options_but_keeps_subscripts() {
    let filter = "if x[_n-1] > M[1,2] & x[_n==1] != .a";
    for ending in [
        " in -10/L [pw=w], detail",
        " [aw = M[1,2]]",
        "[fweight /* note */ = count]",
        " [`wtype' = `wvar']",
        " using sample.dta, clear",
        ", if(fake)",
        " // tail",
    ] {
        let source = format!("reg y x {filter}{ending}");
        assert_eq!(qualifiers(&source), [Some(filter)], "{source:?}");
    }
    assert_eq!(
        qualifiers("sum x in 1/5 if(x>0)\nreg y x [iw=w] if ok"),
        [Some("if(x>0)"), Some("if ok")]
    );
}

#[test]
fn programming_conditions_and_hidden_keywords_are_not_sample_filters() {
    for source in [
        "if x > 0 {",
        "capture if _rc == 0 sum x if y",
        "else if x == 0 {",
        "foreach key in if x {",
        "local sample if price>0",
        "glo sample if price>0",
        "by id, sort: display \"if fake\" /* if x */",
        r#"display `"if a "if x" "'"#,
        "gen x=cond(a, if, b)",
        "gen x = if(a, b, c)",
        "summarize x, if(fake) opt(if yes)",
        "syntax varlist [if] [in]",
        "`cmd' x if y",
        "sum if`suffix' `prefix'if $if `if' ifelse",
        "count if /* missing */",
        "list x if in 1/2",
        "list x if x>0 if y>0",
    ] {
        assert_eq!(qualifiers(source), [None], "{source:?}");
    }
}

#[test]
fn graph_qualifiers_are_distinct_from_plot_qualifiers() {
    for plots in [
        "twoway (scatter y x if a, ms(o)) (lfit y x if b)",
        "graph twoway scatter y x if a, ms(o) || lfit y x if b ||",
        "scatter y x if a || lfit y x if b ||",
    ] {
        assert_eq!(qualifiers(&format!("qui {plots}, legend(off)")), [None]);
        let source = format!("{plots} if age>18 in 1/10, title(\"if a || b\")");
        assert_eq!(qualifiers(&source), [Some("if age>18")]);
    }
    assert_eq!(qualifiers("tw scatter y x if a || lfit y x if b"), [None]);
    assert_eq!(qualifiers("mixed y x if ok || id:, reml"), [Some("if ok")]);
}

#[test]
fn semicolon_mode_respects_command_boundaries_and_excludes_terminators() {
    let source = "#delimit ;\ncount if x // in 2\n > 0 /* tail */ ; list if y; #delimit cr\nsum x";
    assert_eq!(
        qualifiers(source),
        [None, Some("if x // in 2\n > 0"), Some("if y"), None, None]
    );
}
