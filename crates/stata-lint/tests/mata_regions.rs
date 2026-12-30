use stata_lint::lint;

#[test]
fn mata_is_opaque_but_stata_diagnostics_keep_their_original_offsets() {
    let source = "display \"first\nmata:\n  \"ignored\nend\nmata f(\"ignored\nmata: \"ignored\r\ndisplay 变量 \"last\n/* missing";
    let issues = lint(source);
    let actual: Vec<_> = issues.iter().map(|d| (d.code, d.offset)).collect();
    assert_eq!(
        actual,
        [
            ("ST001", source.find("\"first").unwrap()),
            ("ST001", source.find("\"last").unwrap()),
            ("ST002", source.find("/* missing").unwrap()),
        ]
    );
}

#[test]
fn unterminated_mata_does_not_emit_stata_diagnostics() {
    assert!(lint("mata:\n  \"unclosed\n  /* open").is_empty());
}
