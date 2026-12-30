use stata_lint::{Severity, lint};

#[test]
fn severity_labels_are_lowercase() {
    assert_eq!(Severity::Error.to_string(), "error");
    assert_eq!(Severity::Warning.to_string(), "warning");
    assert_eq!(Severity::Style.to_string(), "style");
}

#[test]
fn ordinary_quotes_in_display_and_its_abbreviations_warn() {
    for name in ["di", "dis", "disp", "displ", "displa", "display"] {
        let source = format!("cap noi: qui /* note */ {name} as text ///\r\n  \"open");
        let issues = lint(&source);
        assert_eq!(issues.len(), 1, "{name}");
        let issue = &issues[0];
        assert_eq!(issue.severity, Severity::Warning, "{name}");
        assert_eq!(issue.code, "ST001");
        assert_eq!(issue.message, "Unterminated string literal");
        assert_eq!(&source[issue.offset..], "\"open");
    }
}

#[test]
fn only_the_literal_command_name_and_ordinary_opener_qualify() {
    for source in [
        "display `\"open",
        "d \"open",
        "displayx \"open",
        "di`suffix' \"open",
        "gen display = \"open",
        "display ///\n /* unclosed",
    ] {
        let issues = lint(source);
        assert_eq!(issues.len(), 1, "{source}");
        assert_eq!(issues[0].severity, Severity::Error, "{source}");
    }
}

#[test]
fn severity_follows_logical_commands_in_source_order() {
    let source = "di \"first\nlocal x \"second\n#delimit ;\nlist x; quietly display\n\"third";
    let issues = lint(source);
    let actual: Vec<_> = issues.iter().map(|d| (d.severity, d.offset)).collect();
    assert_eq!(
        actual,
        [
            (Severity::Warning, source.find("\"first").unwrap()),
            (Severity::Error, source.find("\"second").unwrap()),
            (Severity::Warning, source.find("\"third").unwrap()),
        ]
    );
}
