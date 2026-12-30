use stata_lint::{Severity, lint};

#[test]
fn missing_continuation_points_at_the_marker_even_with_trailing_trivia() {
    for tail in [
        "",
        "   ",
        " note /// ignored",
        "\n",
        "\r\n\t ",
        "\r\r",
        " note\r\n  // no code",
        "\n  /* nested /* note */ */\n",
    ] {
        let source = format!("di 变量 /* note */ ///{tail}");
        let issues = lint(&source);
        assert_eq!(issues.len(), 1, "{source:?}");
        assert_eq!(issues[0].severity, Severity::Error);
        assert_eq!(issues[0].code, "ST011");
        assert_eq!(issues[0].offset, source.find("///").unwrap());
    }
}

#[test]
fn only_the_last_unfulfilled_marker_of_each_command_is_reported() {
    let source = "di 1 /// ok\r\n + 2 /// next\r\n /// last\r\n\r\nlist ]\ncount /// final";
    let actual: Vec<_> = lint(source).iter().map(|d| (d.code, d.offset)).collect();
    assert_eq!(
        actual,
        [
            ("ST011", source.find("/// last").unwrap()),
            ("ST004", source.find(']').unwrap()),
            ("ST011", source.find("/// final").unwrap()),
        ]
    );
}

#[test]
fn only_stata_commands_with_no_continuation_are_flagged() {
    for source in [
        "di 2 /// note\r\n ///\r /* nested */ * 3",
        "di 1\n /// comment only",
        "/* note */ ///",
        "* ignored ///\ncontinued ///",
        "di 1 // ignored ///",
        "di 1 /* /// */",
        r#"di "///" `"///"'"#,
        "python: x = 1 # ///",
        "mata: x = 1 ///",
        "python:\n  # ///\nend\nmata:\n  // ///\nend",
        "#delimit ;\nlist x ///\n y; ///",
    ] {
        assert!(lint(source).is_empty(), "{source:?}");
    }
}
