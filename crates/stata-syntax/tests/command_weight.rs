use stata_syntax::{commands_from_tokens, lex};

fn weights(source: &str) -> Vec<Option<&str>> {
    let tokens = lex(source);
    commands_from_tokens(&tokens)
        .iter()
        .map(|command| {
            command
                .weight_qualifier(source, &tokens)
                .map(|span| &source[span.start..span.end])
        })
        .collect()
}

#[test]
fn weight_names_and_abbreviations_include_both_brackets() {
    for name in ["aweight", "fweight", "iweight", "pweight"] {
        for end in 2..=name.len() {
            let weight = format!("[{}=w]", &name[..end]);
            let source = format!("reg y x {weight} /* tail */, robust");
            assert_eq!(weights(&source), [Some(weight.as_str())], "{source:?}");
        }
    }
}

#[test]
fn expressions_and_sample_qualifiers_keep_separate_source_ranges() {
    let filter = "if x[_n-1] > M[1,2] & x[aw==1] != .";
    let weight = "[pw = 1/cond(ok, M[1,j[_n]], `scale' * ${prob})]";
    for tail in [
        format!("{filter} in 1/5{weight}"),
        format!("{weight} {filter} in 1/5"),
        format!("{filter}{weight} in 1/5"),
    ] {
        let source = format!("cap: bysort 省 (年), sort: qui reg y x {tail}, vce(cluster 省)");
        let tokens = lex(&source);
        let command = &commands_from_tokens(&tokens)[0];
        for (actual, expected) in [
            (command.weight_qualifier(&source, &tokens), weight),
            (command.if_qualifier(&source, &tokens), filter),
            (command.in_qualifier(&source, &tokens), "in 1/5"),
        ] {
            let span = actual.unwrap();
            assert_eq!(&source[span.start..span.end], expected, "{source:?}");
        }
    }
}

#[test]
fn comments_strings_and_continuations_stay_inside_the_weight() {
    let weight = "[ /* ] */ fw /* count */ = /// ]\r\n  cond(组==\"]\", 1, n[_n-1]) ]";
    let source =
        format!("#delimit ;\nreg y x {weight} /* tail */; sum 变量 [iw=\n w]; #delimit cr\nlist x");
    assert_eq!(
        weights(&source),
        [None, Some(weight), Some("[iw=\n w]"), None, None]
    );
}

#[test]
fn subscripts_and_weights_outside_the_main_command_are_ignored() {
    for source in [
        "gen x = y[_n-1] + M[1,2] + z[aw==1]",
        "sum x if x[_n==1] == 0",
        "reg y x [unknown=w]",
        "display f([aw=w]) M[1,x[fw=n]] {[pw=p]}",
        "display \"[aw=w]\" /* [fw=n] */ // [pw=p]",
        "by id, opt([pw=p]): reg y x, opt([aw=w])",
        "local opts [fw=count]",
        "if ok reg y x [aw=w]",
        "twoway (scatter y x [aw=w]) (lfit y x)",
        "tw scatter y x [aw=w] || lfit y x [fw=f]",
        "mixed y x || id: z [pw=p]",
    ] {
        assert_eq!(weights(source), [None], "{source:?}");
    }
    assert_eq!(weights("mixed y x [pw=p] || id:, reml"), [Some("[pw=p]")]);
}

#[test]
fn empty_incomplete_or_duplicate_weights_are_not_reported() {
    for weight in [
        "[]",
        "[aw]",
        "[pw=]",
        "[fw = /* count */ ]",
        "[iw=()]",
        "[aw = w",
        "[pw=M[1,2]",
        "[fw=cond(x, 1, 2]]",
        "[iw=`open]",
        "[fw=n] if ok [pw=p]",
    ] {
        let source = format!("reg y x {weight}");
        assert_eq!(weights(&source), [None], "{source:?}");
    }
}
