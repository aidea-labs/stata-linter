use stata_lint::{Severity, lint};

fn assert_missing(source: &str, offset: usize) {
    let issues = lint(source);
    assert_eq!(issues.len(), 1, "{source:?}: {issues:?}");
    assert_eq!(issues[0].severity, Severity::Error);
    assert_eq!(issues[0].code, "ST012");
    assert_eq!(issues[0].offset, offset, "{source:?}");
}

#[test]
fn missing_terminator_points_just_after_the_last_code_token() {
    for command in [
        "count",
        "regress y\n   变量",
        "di \"a;\n#delimit cr;\"",
        r#"di `"outer `"inner;"' ;"'"#,
        "di 1 /// ;\n + 2 /* ; */\n + 3",
    ] {
        let code = format!("#delimit ;\nlist; {command}");
        for tail in [
            "",
            "\r\n",
            " /* ; /* ; */ */  // ;\r\n\n",
            "\n// #delimit cr;",
        ] {
            assert_missing(&format!("{code}{tail}"), code.len());
        }
    }
}

#[test]
fn a_reset_ends_the_incomplete_command_and_restores_newline_mode() {
    for newline in ["\n", "\r", "\r\n"] {
        let code = format!("#d ;{newline}di 变量{newline}  + 2");
        for reset in ["#delimit cr", "#delimit cr;", "#d /* ; */ cr // ;"] {
            let source =
                format!("{code} // ;{newline}  /* note */ {reset}{newline}list{newline}count");
            assert_missing(&source, code.len());
        }
    }
}

#[test]
fn recovered_commands_retain_their_own_diagnostics_in_order() {
    let source = "#delimit ;\nlist x\n#delimit cr; di ]\n#delimit ;\ncount";
    let actual: Vec<_> = lint(source).iter().map(|d| (d.code, d.offset)).collect();
    assert_eq!(
        actual,
        [
            ("ST012", source.find("\n#delimit cr").unwrap()),
            ("ST004", source.find(']').unwrap()),
            ("ST012", source.len()),
        ]
    );
}

#[test]
fn complete_commands_directives_and_comments_need_no_extra_terminator() {
    for source in [
        "",
        "di 1; di 2\ncount",
        "#delimit ;",
        "#delimit ;\n;;; // ;\n/* ; */ \n * just a comment",
        "#delimit ;\n#delimit cr\ncount",
        "#delimit ;\nlist x\n y // ;\n /* ; */ ; count; #delimit cr; clear",
        "#delimit ;\ndi \"a;\n#delimit cr;\" /* ; */ ;",
        "#delimit ;\nregress y i.x\n #d cr z; list;",
        "#delimit ;\nmata: f(\";\"); python: print(';');",
        "#delimit ;\nquietly mata:;\n x = 2\nend\ncount;",
        "#delimit ;\npython:;\n print(';')\nend",
    ] {
        assert!(lint(source).is_empty(), "{source:?}");
    }
}

#[test]
fn incomplete_tokens_and_dangling_continuations_do_not_cascade() {
    for (tail, code) in [
        ("\"open;", "ST001"),
        ("1 // ;\n /* open;", "ST002"),
        ("`name", "ST009"),
        ("${name", "ST010"),
        ("1 /// ;\n", "ST011"),
    ] {
        let source = format!("#delimit ;\ndi {tail}");
        let issues = lint(&source);
        assert_eq!(issues.len(), 1, "{source:?}: {issues:?}");
        assert_eq!(issues[0].code, code);
    }
}
