use stata_syntax::{TokenKind, commands, commands_from_tokens, global_macros, lex, local_macros};

fn assert_commands(source: &str, expected: &[&str]) {
    let tokens = lex(source);
    let actual = commands_from_tokens(&tokens);
    assert_eq!(actual, commands(source));
    assert_eq!(actual.len(), expected.len(), "{source:?}");

    let mut previous_end = 0;
    for (command, &text) in actual.into_iter().zip(expected) {
        let span = command.span;
        assert!(span.start >= previous_end);
        assert_eq!(&source[span.start..span.end], text);
        let parts = &tokens[command.token_range];
        assert_eq!(parts.first().unwrap().span.start, span.start);
        assert_eq!(parts.last().unwrap().span.end, span.end);
        previous_end = span.end;
    }
}

#[test]
fn empty_lines_and_comments_do_not_create_commands() {
    for source in [
        "",
        "\r\n \t\r \n",
        " * note ///\r\nignored\n // comment ///\n///\n",
        "/* outer\n/* inner */ */\n/* unfinished",
    ] {
        assert_commands(source, &[]);
    }
    assert_commands(
        "  /* 前 */ clear \t // tail ///\n\n  sum  变量 /* unfinished\nignored",
        &["clear", "sum  变量"],
    );
}

#[test]
fn input_observations_are_opaque_after_the_complete_header() {
    let header = "cap: qui inp str20 城市 ///\r\n  int 数值";
    let rows = "  中文,数据\r\nend 1\r `hidden' $hidden\n/*\r\n\tend";
    let source = format!("{header}\n{rows} // done\rlist 城市");
    assert_commands(&source, &[header, "list 城市"]);
    let tokens = lex(&source);
    let data = tokens
        .iter()
        .find(|t| t.kind == TokenKind::InputData)
        .unwrap();
    assert_eq!(&source[data.span.start..data.span.end], rows);
    assert!(local_macros(&source).is_empty());
    assert!(global_macros(&source).is_empty());

    for end in ["end", "end;"] {
        let source = format!("#d ;\ninput x;\r\n a,b;\r\n{end}\nlist x;\n#d cr\nclear");
        assert_commands(&source, &["#d ;", "input x;", "list x;", "#d cr", "clear"]);
    }
}

#[test]
fn only_a_literal_input_command_starts_observations() {
    let source =
        "* inp x\n// input y\nlocal name input\ndi ///\n  input\ninputs x\ninput`suffix'\nlist";
    assert_commands(
        source,
        &[
            "local name input",
            "di ///\n  input",
            "inputs x",
            "input`suffix'",
            "list",
        ],
    );
}

#[test]
fn each_continuation_suppresses_only_the_next_newline() {
    let joined = "display 2 /// note\r\n ///\n\t/**/ * 3";
    let source = format!(" {joined} // done\rclear ///\n\ncount ///");
    assert_commands(&source, &[joined, "clear", "count"]);
}

#[test]
fn nested_block_comments_keep_internal_newlines_in_the_command() {
    let joined = "regress 变量 /* outer\r\n/* inner */\n /// */ price";
    let source = format!("/* header */ {joined} /* tail */\nlist\n");
    assert_commands(&source, &[joined, "list"]);
}

#[test]
fn comment_markers_in_strings_do_not_join_lines() {
    let plain = r#"display " // /// /* ""#;
    let compound = r#"display `"outer `"inner"' /// /* "'"#;
    let open = r#"display "open ///"#;
    let source = format!("{plain}\r\n{compound}\n{open}\rclear");
    assert_commands(&source, &[plain, compound, open, "clear"]);
}

#[test]
fn semicolons_do_not_split_commands_in_newline_mode() {
    assert_commands(
        "display 1; display 2\nlist",
        &["display 1; display 2", "list"],
    );
}

#[test]
fn delimit_switches_between_logical_and_physical_lines() {
    for newline in ["\r", "\n", "\r\n"] {
        let joined = format!("summarize{newline}  变量 ;");
        let continued = format!("display 2 ///{newline}  * 3");
        let source = format!(
            "clear{newline}  #delimit \t; // start{newline};; {joined}count;; list;{newline}\
             #delimit cr{newline}{continued}{newline}display 1; display 2{newline}count"
        );
        assert_commands(
            &source,
            &[
                "clear",
                "#delimit \t;",
                &joined,
                "count;",
                "list;",
                "#delimit cr",
                &continued,
                "display 1; display 2",
                "count",
            ],
        );
    }
}

#[test]
fn comments_and_quoted_semicolons_do_not_change_the_mode_or_end_commands() {
    let plain = "display \"a;\n#delimit cr;\";";
    let compound = r#"display `"outer `"inner;"' ;"';"#;
    let commented = "gen x = /* ; /* ; */ */ 1 // ;\n  + 2 /// ;\n  + 3;";
    let source = format!(
        "#delimit ;\n{plain} {compound}\n{commented}// ;\n/* #delimit cr */ list;\n\
         // ;\n#delimit cr\nclear\ncount"
    );
    assert_commands(
        &source,
        &[
            "#delimit ;",
            plain,
            compound,
            commented,
            "list;",
            "#delimit cr",
            "clear",
            "count",
        ],
    );
}

#[test]
fn semicolon_mode_distinguishes_star_comments_from_multiplication() {
    let comment = "* `hidden' $hidden \";\" /* ; */ // ;\nignored";
    let product = "display `x'\n  * $scale;";
    let source = format!(
        "#delimit ;\nclear;{comment};{product} * another; count;\n\
         #delimit cr\n* ignored; still ignored\nlist"
    );
    assert_commands(
        &source,
        &[
            "#delimit ;",
            "clear;",
            product,
            "count;",
            "#delimit cr",
            "list",
        ],
    );
    let stars: Vec<_> = lex(&source)
        .into_iter()
        .filter(|token| matches!(token.kind, TokenKind::StarComment | TokenKind::Operator))
        .map(|token| (token.kind, &source[token.span.start..token.span.end]))
        .collect();
    assert_eq!(
        stars,
        [
            (TokenKind::StarComment, comment),
            (TokenKind::Operator, "*"),
            (TokenKind::StarComment, "* another"),
            (TokenKind::StarComment, "* ignored; still ignored"),
        ]
    );
    for (references, expected) in [
        (local_macros(&source), "`x'"),
        (global_macros(&source), "$scale"),
    ] {
        assert_eq!(references.len(), 1);
        let span = references[0].span;
        assert_eq!(&source[span.start..span.end], expected);
    }
}

#[test]
fn only_a_directive_at_command_start_switches_delimiters() {
    assert_commands(
        "* #delimit ;\n// #delimit ;\ndisplay \"#delimit ;\"\nx#delimit ;\n\
         #delimited ;\nclear\n#delimit ;\ndisplay 1\n#delimit cr;\nlist\nx",
        &[
            "display \"#delimit ;\"",
            "x#delimit ;",
            "#delimited ;",
            "clear",
            "#delimit ;",
            "display 1\n#delimit cr;",
            "list\nx",
        ],
    );
}

#[test]
fn a_reset_with_a_semicolon_leaves_the_rest_of_the_line_in_newline_mode() {
    assert_commands(
        "#delimit ;\nlist; #delimit cr; display 2; display 3\nclear",
        &[
            "#delimit ;",
            "list;",
            "#delimit cr;",
            "display 2; display 3",
            "clear",
        ],
    );
}

#[test]
fn sample_marginsplot_includes_its_terminating_semicolon() {
    let source = include_str!("fixtures/dirty.do");
    let tokens = lex(source);
    let commands = commands_from_tokens(&tokens);
    let command = commands
        .iter()
        .find(|command| source[command.span.start..].starts_with("marginsplot"))
        .unwrap();
    let line = |offset| source[..offset].matches('\n').count() + 1;
    assert_eq!((line(command.span.start), line(command.span.end)), (39, 44));
    let last = &tokens[command.token_range.end - 1];
    assert_eq!(last.kind, TokenKind::Semicolon);
    assert_eq!(last.span.end, command.span.end);
    assert_eq!(&source[last.span.start..last.span.end], ";");
}

#[test]
fn sample_graph_regression_and_margins_are_distinct_commands() {
    let source = include_str!("fixtures/dirty.do");
    let line = |offset| source[..offset].matches('\n').count() + 1;
    let ranges: Vec<_> = commands(source)
        .iter()
        .map(|command| (line(command.span.start), line(command.span.end)))
        .filter(|&(start, end)| start <= 36 && end >= 23)
        .collect();
    assert_eq!(ranges, [(23, 31), (34, 35), (36, 36)]);
}
