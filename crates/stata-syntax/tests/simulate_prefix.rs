use stata_syntax::{PrefixKind, Span, commands_from_tokens, lex};

fn text(source: &str, span: Span) -> &str {
    &source[span.start..span.end]
}

#[test]
fn separates_simulate_specification_from_main_arguments_and_options() {
    let source = "simulate mean=r(mean), reps(10): summarize mpg, detail";
    let tokens = lex(source);
    let commands = commands_from_tokens(&tokens);
    assert_eq!(commands.len(), 1);
    let command = &commands[0];
    let head = command.head(source, &tokens).unwrap();
    assert_eq!(text(source, head.name), "summarize");
    assert_eq!(head.prefixes.len(), 1);
    assert_eq!(head.prefixes[0].kind, PrefixKind::Simulate);
    assert_eq!(text(source, head.prefixes[0].name), "simulate");
    assert_eq!(
        text(source, head.prefixes[0].span),
        "simulate mean=r(mean), reps(10):"
    );
    assert_eq!(
        text(source, command.arguments(source, &tokens).unwrap()),
        "mpg"
    );
    assert_eq!(
        text(source, command.options(source, &tokens).unwrap().span),
        ", detail"
    );
}

#[test]
fn top_level_separator_respects_named_statistics_macros_quotes_and_comments() {
    for header in [
        "simul (stats: avg=(r(mean))), reps(`c(k)') saving(\"a:b\"):",
        "simul `: word 1 of `stats'', reps(2) /* : */:",
        "simulate (stats: avg=(r(mean))), reps(2):",
        r#"simulate mean=r(mean), reps(2) saving("a:b"):"#,
        "simulate `: word 1 of `stats'', reps(2) /* : */:",
        "simulate, reps(2):",
        "simulate mean=r(mean), /// comment :\r\n reps(2):",
    ] {
        let source = format!("cap: {header} qui summarize 变量 if ok, detail");
        let tokens = lex(&source);
        let commands = commands_from_tokens(&tokens);
        assert_eq!(commands.len(), 1, "{source}");
        let cmd = &commands[0];
        let h = cmd
            .head(&source, &tokens)
            .unwrap_or_else(|| panic!("{source}: {tokens:?}"));
        assert_eq!(text(&source, h.name), "summarize", "{source}");
        assert_eq!(
            h.prefixes.iter().map(|p| p.kind).collect::<Vec<_>>(),
            [
                PrefixKind::Capture,
                PrefixKind::Simulate,
                PrefixKind::Quietly,
            ]
        );
        assert_eq!(text(&source, h.prefixes[1].span), header);
        assert_eq!(
            text(&source, cmd.arguments(&source, &tokens).unwrap()),
            "变量"
        );
        assert_eq!(
            text(&source, cmd.if_qualifier(&source, &tokens).unwrap()),
            "if ok"
        );
        assert_eq!(
            text(&source, cmd.options(&source, &tokens).unwrap().span),
            ", detail"
        );
    }
}

#[test]
fn incomplete_simulation_does_not_infer_an_inner_command() {
    for source in [
        "simul",
        "simul avg=r(mean), reps(2):",
        "simul`suffix' avg=r(mean), reps(2): summarize x",
        "simulate mean=r(mean), reps(2)",
        "simulate mean=r(mean), reps(2):",
        "simulate:",
        "simulate: summarize x",
        "simulate (stats: avg=r(mean), reps(2): summarize x",
        "simulate mean=r(mean), reps(2): `cmd' x",
        "simulate `broken: name', reps(2): summarize x",
        "simulate `: word 1 of `stats', reps(2): summarize x",
    ] {
        let tokens = lex(source);
        let commands = commands_from_tokens(&tokens);
        assert_eq!(commands.len(), 1, "{source}");
        assert!(commands[0].head(source, &tokens).is_none(), "{source}");
    }
}

#[test]
fn semicolon_boundaries_are_preserved_for_both_simulation_spellings() {
    let source = "#delimit ;\nsimulate mean=r(mean), reps(2); count; simulate, reps(2): sum mpg;\n#delimit cr\nsimul x\nsimul, reps(2): sum mpg";
    let tokens = lex(source);
    let heads: Vec<_> = commands_from_tokens(&tokens)
        .iter()
        .map(|command| {
            command
                .head(source, &tokens)
                .map(|h| (text(source, h.name), h.prefixes.len()))
        })
        .collect();
    assert_eq!(
        heads,
        [
            None,
            None,
            Some(("count", 0)),
            Some(("sum", 1)),
            None,
            None,
            Some(("sum", 1)),
        ]
    );
}

#[test]
fn only_simul_and_simulate_are_simulation_prefixes() {
    for name in [
        "sim",
        "simu",
        "simul",
        "simula",
        "simulat",
        "simulate",
        "simulate2",
    ] {
        let source = format!("{name} avg=r(mean), reps(2): summarize x");
        let tokens = lex(&source);
        let command = &commands_from_tokens(&tokens)[0];
        let head = command.head(&source, &tokens).unwrap();
        if matches!(name, "simul" | "simulate") {
            assert_eq!(text(&source, head.name), "summarize");
            assert_eq!(head.prefixes.len(), 1);
            let prefix = head.prefixes[0];
            assert_eq!(prefix.kind, PrefixKind::Simulate);
            assert_eq!(text(&source, prefix.name), name);
            assert_eq!(
                text(&source, prefix.span),
                format!("{name} avg=r(mean), reps(2):")
            );
            assert_eq!(
                text(&source, command.arguments(&source, &tokens).unwrap()),
                "x"
            );
            assert_eq!(command.options(&source, &tokens), None);
        } else {
            assert_eq!(text(&source, head.name), name);
            assert!(head.prefixes.is_empty());
        }
    }
}

#[test]
fn recognizes_complete_computed_macro_fragments_without_expanding_them() {
    for header in [
        "simulate `macval(stats)', reps(2):",
        "simulate avg=r(mean), reps(`c(k)'):",
        "simulate `stats`=1+1'', reps(2):",
        "simulate `stats`c(k)'', reps(2):",
        "simulate `stats$index', reps(2):",
        "simulate avg=r(mean), reps(`++i'):",
        "simulate avg=r(mean), reps(`i++'):",
    ] {
        let source = format!("{header} summarize x");
        let tokens = lex(&source);
        let commands = commands_from_tokens(&tokens);
        let head = commands[0]
            .head(&source, &tokens)
            .unwrap_or_else(|| panic!("{source}"));
        assert_eq!(text(&source, head.name), "summarize");
        assert_eq!(text(&source, head.prefixes[0].span), header);
    }
    for source in [
        "simulate `macval(stats), reps(2): summarize x",
        "simulate avg=r(mean), reps(`c(k)): summarize x",
        "simulate `stats`=1+1', reps(2): summarize x",
    ] {
        let tokens = lex(source);
        assert!(
            commands_from_tokens(&tokens)[0]
                .head(source, &tokens)
                .is_none(),
            "{source}"
        );
    }
}
