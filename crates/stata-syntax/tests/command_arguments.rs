use stata_syntax::{commands_from_tokens, lex};

fn arguments(source: &str) -> Vec<Option<&str>> {
    let tokens = lex(source);
    commands_from_tokens(&tokens)
        .iter()
        .map(|command| {
            command
                .arguments(source, &tokens)
                .map(|span| &source[span.start..span.end])
        })
        .collect()
}

#[test]
fn custom_commands_keep_their_varlist_after_all_prefixes() {
    let body = "省  c.mpg##i.foreign /* if in */ /// note,\r\n  L(1/3).price `controls'";
    for ending in [
        "if x > 0 in 1/5 [pw = w], robust",
        "in -5/L if ok",
        "[aw = M[1, 2]] if ok",
        ", vce(cluster 省)",
        "// end",
    ] {
        let source = format!(
            "cap: bysort 省 (year), sort: qui _估计2 /* before */ {body} /* after */ {ending}"
        );
        assert_eq!(arguments(&source), [Some(body)], "{source:?}");
    }
}

#[test]
fn expressions_keep_nested_commas_keywords_subscripts_and_strings() {
    for body in [
        r#"double 结果=cond(inlist(x, 1, 2), M[1,j[_n]], y[aw==1])"#,
        r#"x = if(a, "if, in", `"in "quoted" [aw=w]"')"#,
        "x = f(if, in, [pw=w]) + M[in,2] + {a, if, in}",
        "if`suffix' `prefix'in ${if} `in' ifelse inrange",
    ] {
        let source = format!("gen {body} if(x > 0) in 1/3, opt(if)");
        assert_eq!(arguments(&source), [Some(body)], "{source:?}");
    }
    assert_eq!(arguments("gen x=y[_n-1][fw=n]"), [Some("x=y[_n-1]")]);
}

#[test]
fn empty_arguments_never_include_prefixes_qualifiers_or_options() {
    for source in [
        "clear",
        "qui count /* nothing */",
        "cap by id, sort: count if ok",
        "list in 2/4",
        "sum [iw=w], detail",
        "marginsplot, title(\"Plot\")",
        "count if",
        "list in",
        "qui:",
        "by id, sort:",
        "`cmd' x",
        "}",
    ] {
        assert_eq!(arguments(source), [None], "{source:?}");
    }
}

#[test]
fn semicolon_commands_trim_the_edges_and_keep_internal_newlines() {
    let source = "#delimit ;\nlist x // ;\n y /* tail */ ; clear; sum x; #delimit cr\nreg y x";
    assert_eq!(
        arguments(source),
        [None, Some("x // ;\n y"), None, Some("x"), None, Some("y x")]
    );
}

#[test]
fn nested_plots_and_macro_contents_keep_their_own_qualifiers() {
    let plots = "(scatter y x if a, ms(o)) (lfit y x in 1/5)";
    let source = format!("twoway {plots}, legend(off)\nlocal sample if ok in 1/10 [aw=w]");
    assert_eq!(
        arguments(&source),
        [Some(plots), Some("sample if ok in 1/10 [aw=w]")]
    );
}

#[test]
fn graph_arguments_include_the_qualifiers_and_options_of_each_plot() {
    let plots = "scatter y x if a, ms(o) || lfit y x in 1/5, lcolor(blue)";
    let source = format!("tw {plots}");
    assert_eq!(arguments(&source), [Some(plots)]);
    let body = format!("{plots} ||");
    for ending in [", legend(off)", " if ok in 1/2, title(\"Plot\")"] {
        let source = format!("twoway {body}{ending}");
        assert_eq!(arguments(&source), [Some(body.as_str())]);
    }
    assert_eq!(arguments("mixed y x if ok || id:, reml"), [Some("y x")]);
}
