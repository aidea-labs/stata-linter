use stata_syntax::{commands_from_tokens, lex};

fn ranges(source: &str) -> Vec<Option<&str>> {
    let tokens = lex(source);
    commands_from_tokens(&tokens)
        .iter()
        .map(|command| {
            command
                .in_qualifier(source, &tokens)
                .map(|span| &source[span.start..span.end])
        })
        .collect()
}

#[test]
fn single_observations_and_ranges_keep_their_original_spelling() {
    for range in [
        "in 7", "in -1", "in f", "in L", "in 2/10", "in -5/-2", "in F / l", "in f/12", "in -10/L",
    ] {
        let source = format!("quietly list 变量 {range} /* tail */ , clean");
        assert_eq!(ranges(&source), [Some(range)], "{source:?}");
    }
}

#[test]
fn complete_macro_endpoints_keep_their_original_spelling() {
    for range in [
        "in `n'",
        "in $obs",
        "in 1/`end'",
        "in $lo/${hi}",
        "in -`k'/L",
        "in `start' /* note */ / -${end`i'}",
    ] {
        let source = format!("list 变量 {range} if ok, clean");
        assert_eq!(ranges(&source), [Some(range)], "{source:?}");
    }
}

#[test]
fn ranges_are_separate_from_filters_weights_and_using() {
    for source in [
        "reg y x if inlist(x, 1, 2) in 1/5 [pw=w], robust",
        "reg y x in 1/5[aw=M[1,2]] if x[_n-1]>1",
        "reg y x [iw=w] in 1/5 if(x>0)",
        "use x in 1/5 using sample.dta, clear",
        "mixed y x in 1/5 || id:, reml",
    ] {
        assert_eq!(ranges(source), [Some("in 1/5")], "{source:?}");
    }
}

#[test]
fn spans_preserve_internal_trivia_and_exclude_terminators() {
    let range = "in /* note */ -8 /// in 5\r\n  / L";
    let source = format!(
        "#delimit ;\ncap: bysort 省 (year), sort: qui _估计 x {range} /* end */ ;\n\
         list x in 3; #delimit cr\ncount"
    );
    assert_eq!(
        ranges(&source),
        [None, Some(range), Some("in 3"), None, None]
    );
}

#[test]
fn loops_strings_comments_and_nested_keywords_do_not_select_observations() {
    for source in [
        "foreach i in 1",
        "cap foreach i in 1 2 3 {",
        "forv i in 1",
        "forval i in 1",
        "for num 1 2: list x in 1",
        "local subset in 1/2",
        "glo subset in -1",
        "if ok list x in 1",
        r#"display "in 1/2" `"in 3"'"#,
        "sum x /* in 4 */ // in 5",
        "count if inrange(x, 1, 3)",
        "display f(in 1) M[in 2] {in 3}",
        "by id, opt(in 2): list x, in 3",
        "list x `prefix'in 2",
        "list x in`suffix' 3",
        "syntax varlist [if] [in]",
    ] {
        assert_eq!(ranges(source), [None], "{source:?}");
    }
}

#[test]
fn individual_plot_ranges_are_distinct_from_the_graph_range() {
    for plots in [
        "twoway (scatter y x in 1/2) (lfit y x in 3/4)",
        "graph twoway scatter y x in 1/2, ms(o) || lfit y x in 3/4 ||",
        "scatter y x in 1/2 || lfit y x in 3/4 ||",
    ] {
        assert_eq!(ranges(&format!("{plots}, legend(off)")), [None]);
        for filter in ["", "if ok "] {
            let source = format!("{plots} {filter}in -5/L, title(\"in 2\")");
            assert_eq!(ranges(&source), [Some("in -5/L")], "{source:?}");
        }
    }
    assert_eq!(ranges("tw scatter y x in 1/2 || lfit y x in 3/4"), [None]);
}

#[test]
fn incomplete_or_ambiguous_ranges_are_not_truncated() {
    for range in [
        "in",
        "in -",
        "in x",
        "in 1.5",
        "in 3abc",
        "in /4",
        "in 1/",
        "in 2/-",
        "in `open",
        "in -${open/L",
        "in 1/`end",
        "in $lo/${hi",
        "in 1/${end`i}",
        "in 1/2/3",
        "in 2 in 3",
        "in 2 if ok in 3",
    ] {
        let source = format!("list x {range}");
        assert_eq!(ranges(&source), [None], "{source:?}");
    }
}
