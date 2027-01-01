use stata_syntax::{CommandOptions, Span, commands_from_tokens, lex};

fn text(source: &str, span: Span) -> &str {
    &source[span.start..span.end]
}

fn options(source: &str) -> Option<CommandOptions> {
    let tokens = lex(source);
    let commands = commands_from_tokens(&tokens);
    assert_eq!(commands.len(), 1);
    commands[0].options(source, &tokens)
}

fn items<'a>(source: &'a str, list: &CommandOptions) -> Vec<&'a str> {
    list.items
        .iter()
        .map(|item| text(source, item.span))
        .collect()
}

#[test]
fn sample_plot_exposes_only_graph_options() {
    let source = include_str!("fixtures/dirty.do");
    let tokens = lex(source);
    let commands = commands_from_tokens(&tokens);
    let plot = commands
        .iter()
        .find(|command| text(source, command.span).starts_with("twoway"))
        .unwrap();
    let list = plot.options(source, &tokens).unwrap();
    assert_eq!(text(source, list.comma), ",");
    assert_eq!(list.comma.start, source.find(",   ///\ntitle").unwrap());
    assert_eq!(list.span.start, list.comma.start);
    assert_eq!(list.span.end, plot.span.end);
    assert_eq!(
        items(source, &list),
        [
            r#"title("Price and fuel economy")"#,
            r#"xtitle("Miles per gallon")"#,
            r#"ytitle("`price_label'")"#,
            r#"legend(order(1 "Domestic"   2 "Foreign" 3 "Pooled fit")   rows(1))"#,
            r#"note(`"Data from Stata's "auto" example"')"#,
            "name(price_mpg,replace)",
        ]
    );
}

#[test]
fn pipe_separated_plots_keep_their_own_options() {
    for graph in [
        "twoway",
        "graph twoway",
        "tw",
        "two",
        "gr twow",
        "graph twowa",
    ] {
        let plots = format!("qui {graph} scatter y x, mcolor(red) || lfit y x, lcolor(blue)");
        assert_eq!(options(&plots), None);
        let source = format!("{plots} || ///\n ,title(\"a ||, b\") legend(off)");
        let list = options(&source).unwrap();
        assert_eq!(text(&source, list.span), ",title(\"a ||, b\") legend(off)");
        assert_eq!(items(&source, &list), ["title(\"a ||, b\")", "legend(off)"]);
    }
    for name in ["twow", "twowa", "gra", "grap"] {
        let source = format!("{name} y x, one || other y x, two");
        let list = options(&source).unwrap();
        assert_eq!(text(&source, list.span), ", one || other y x, two");
    }
    let source = "mixed y x || id:, reml";
    assert_eq!(items(source, &options(source).unwrap()), ["reml"]);
}

#[test]
fn macro_fragments_are_not_reported_as_literal_names() {
    let source = "_custom x, no`flag' `prefix'opt(inside) ${opts} robust empty()";
    let list = options(source).unwrap();
    assert_eq!(items(source, &list), ["robust", "empty()"]);
    assert_eq!(text(source, list.items[1].argument.unwrap()), "");
}

#[test]
fn prefix_options_and_expression_commas_are_outside_the_main_list() {
    let source = "cap: bysort 省 (year), sort rc0: qui _估计2 x if inlist(x, 1, f(2,3)) \
                  [aw=M[1,2]] /* , fake */ ,vce(cluster 省) small // , more";
    let list = options(source).unwrap();
    assert_eq!(text(source, list.span), ",vce(cluster 省) small");
    assert_eq!(items(source, &list), ["vce(cluster 省)", "small"]);
    let vce = list.items[0];
    assert_eq!(text(source, vce.name), "vce");
    assert_eq!(text(source, vce.argument.unwrap()), "cluster 省");
    assert_eq!(list.items[1].name, list.items[1].span);
    assert_eq!(list.items[1].argument, None);
}

#[test]
fn repeated_options_preserve_internal_comments_strings_and_continuations() {
    let first = "at /* , */ /// comment (\r\n (x=(1(2)5) y=cond(z, 1, 2))";
    let title = r#"title(`"中文 ), "quoted" `"nested, ("' "')"#;
    let source = format!("margins, {first} ///\n at(x=0) {title} `rest' name(g, replace)");
    let list = options(&source).unwrap();
    assert_eq!(
        items(&source, &list),
        [first, "at(x=0)", title, "name(g, replace)"]
    );
    assert_eq!(text(&source, list.items[0].name), "at");
    assert_eq!(
        text(&source, list.items[0].argument.unwrap()),
        "x=(1(2)5) y=cond(z, 1, 2)"
    );
}

#[test]
fn semicolon_mode_excludes_trailing_trivia_and_terminators() {
    let source = "#delimit ;\nmarginsplot ,\n recast(line) // ,\n title(\"a;,b\")\n\
                  name(g,replace) /* tail */ ; sum x,detail;\n#delimit cr\nlist x";
    let tokens = lex(source);
    let lists: Vec<_> = commands_from_tokens(&tokens)
        .iter()
        .filter_map(|command| command.options(source, &tokens))
        .collect();
    assert_eq!(lists.len(), 2);
    assert_eq!(
        text(source, lists[0].span),
        ",\n recast(line) // ,\n title(\"a;,b\")\nname(g,replace)"
    );
    assert_eq!(
        items(source, &lists[0]),
        ["recast(line)", "title(\"a;,b\")", "name(g,replace)"]
    );
    assert_eq!(text(source, lists[1].span), ",detail");
}

#[test]
fn no_option_list_is_inferred_from_a_prefix_or_nested_comma() {
    for source in [
        "by id, sort: summarize x",
        "by id, sort:",
        "twoway (scatter y x, mcolor(red)) (lfit y x, lcolor(blue))",
        "gen x = cond(missing(a, b), 1, 2)",
        "display M[1,2] {a,b} \"x, y\" /* , */",
        "test x(foo, y",
        "test x, opt(nested(a, b)",
        "`cmd' x, foo",
    ] {
        assert_eq!(options(source), None, "{source:?}");
    }
}
