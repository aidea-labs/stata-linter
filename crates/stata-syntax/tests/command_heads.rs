use stata_syntax::{CommandHead, PrefixKind::*, Span, commands_from_tokens, lex};

fn text(source: &str, span: Span) -> &str {
    &source[span.start..span.end]
}

fn head(source: &str) -> Option<CommandHead> {
    let tokens = lex(source);
    let commands = commands_from_tokens(&tokens);
    assert_eq!(commands.len(), 1);
    commands[0].head(source, &tokens)
}

#[test]
fn names_need_no_dictionary_and_do_not_consume_arguments() {
    for name in [
        "reg",
        "reghdfe",
        "_MyCmd2",
        "my估计",
        "qu",
        "ca",
        "QUI",
        "capture2",
        "bysorter",
        "noisily_do",
        "quietlyx",
    ] {
        let source = format!("  {name} by id: qui sum, capture");
        let actual = head(&source).unwrap();
        assert_eq!(text(&source, actual.name), name);
        assert!(actual.prefixes.is_empty());
    }
}

#[test]
fn program_lookup_stops_before_the_first_shadowed_prefix() {
    for tail in ["value,  reps(2): display  1+2", "raw text", "x: `cmd'"] {
        let source = format!("cap: simulate, reps(2): qui simul {tail}");
        let tokens = lex(&source);
        let command = &commands_from_tokens(&tokens)[0];
        let head = command
            .head_with_programs(&source, &tokens, |word| word == "simul")
            .unwrap();
        assert_eq!(text(&source, head.name), "simul");
        let prefixes: Vec<_> = head
            .prefixes
            .iter()
            .map(|p| text(&source, p.span))
            .collect();
        assert_eq!(prefixes, ["cap:", "simulate, reps(2):", "qui"]);

        let outer = command
            .head_with_programs(&source, &tokens, |word| {
                matches!(word, "simulate" | "simul")
            })
            .unwrap();
        assert_eq!(text(&source, outer.name), "simulate");
        assert_eq!(outer.prefixes.len(), 1);
        assert_eq!(
            command.head_with_programs(&source, &tokens, |_| false),
            command.head(&source, &tokens)
        );
    }
}

#[test]
fn legacy_for_is_distinct_from_modern_loops_and_prefixes() {
    let source = "qui for num 1 2: display X";
    let actual = head(source).unwrap();
    assert_eq!(text(source, actual.name), "for");
    assert_eq!(actual.prefixes.len(), 1);
    assert_eq!(actual.prefixes[0].kind, Quietly);
    let tokens = lex(source);
    let args = commands_from_tokens(&tokens)[0]
        .arguments(source, &tokens)
        .unwrap();
    assert_eq!(text(source, args), "num 1 2: display X");
}

#[test]
fn simple_prefixes_allow_abbreviations_with_or_without_a_colon() {
    for (kind, full, min) in [
        (Quietly, "quietly", 3),
        (Noisily, "noisily", 1),
        (Capture, "capture", 3),
    ] {
        for end in min..=full.len() {
            for separator in [" ", ":", " : "] {
                let word = &full[..end];
                let source = format!("{word}{separator}sum x");
                let actual = head(&source).unwrap();
                assert_eq!(text(&source, actual.name), "sum");
                assert_eq!(actual.prefixes.len(), 1);
                let prefix = actual.prefixes[0];
                assert_eq!(prefix.kind, kind);
                assert_eq!(text(&source, prefix.name), word);
                assert_eq!(
                    text(&source, prefix.span),
                    format!("{word}{separator}").trim_end()
                );
            }
        }
    }
}

#[test]
fn prefix_spans_survive_comments_continuations_and_repeated_names() {
    let source = " /* 中文 */ cap /* : */ : /// note\r\n  noi by reg (time), ///\n sort rc0: qui: reg reg, vce(robust)";
    let actual = head(source).unwrap();
    let prefixes: Vec<_> = actual
        .prefixes
        .iter()
        .map(|p| (p.kind, text(source, p.name), text(source, p.span)))
        .collect();
    assert_eq!(
        prefixes,
        [
            (Capture, "cap", "cap /* : */ :"),
            (Noisily, "noi", "noi"),
            (By, "by", "by reg (time), ///\n sort rc0:"),
            (Quietly, "qui", "qui:"),
        ]
    );
    assert_eq!(actual.name.start, source.find("reg reg").unwrap());
    assert_eq!(text(source, actual.name), "reg");
}

#[test]
fn bysort_stops_at_the_outer_colon_only() {
    for word in ["bys", "byso", "bysor", "bysort"] {
        let clause = format!("{word} `group' (year) /* : */ , rc0:");
        let source = format!("{clause} _mycmd price, by(brand)");
        let actual = head(&source).unwrap();
        assert_eq!(text(&source, actual.name), "_mycmd");
        assert_eq!(actual.prefixes.len(), 1);
        assert_eq!(actual.prefixes[0].kind, Bysort);
        assert_eq!(text(&source, actual.prefixes[0].span), clause);
    }
    let source = r#"by id, opt("x:y" nested(a:b)): count"#;
    assert_eq!(text(source, head(source).unwrap().name), "count");
}

#[test]
fn semicolon_mode_and_incomplete_prefixes_respect_command_boundaries() {
    let source =
        "#delimit ;\nby id; qui // note :\n bys id (year): gen x=1; cap; list;\n#delimit cr\ncount";
    let tokens = lex(source);
    let names: Vec<_> = commands_from_tokens(&tokens)
        .iter()
        .map(|command| command.head(source, &tokens).map(|h| text(source, h.name)))
        .collect();
    assert_eq!(
        names,
        [
            None,
            None,
            Some("gen"),
            None,
            Some("list"),
            None,
            Some("count")
        ]
    );
}

#[test]
fn no_name_is_inferred_from_an_argument_or_an_incomplete_prefix() {
    for source in [
        "}",
        "cap {",
        "qui:",
        "by id",
        "by: list",
        "bys id (year: gen",
        "by id, sort:",
        "noi `cmd' x",
        "$cmd y",
        "my`suffix' x",
        "cap$extension x",
        "23 display",
    ] {
        assert_eq!(head(source), None, "{source:?}");
    }
}
