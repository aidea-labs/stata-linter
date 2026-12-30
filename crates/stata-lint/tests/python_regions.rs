use stata_lint::lint;

#[test]
fn python_is_opaque_and_stata_diagnostics_keep_their_offsets() {
    let source = "display \"first\npython:\r\n  # \" /*\n  s = '/*'\n  \"invalid\nend\npython: \"open\r\ndisplay 变量 \"last\n/* missing";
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
fn only_embedded_python_suppresses_stata_diagnostics() {
    assert!(lint("python:\n  \"unclosed\n  /* open").is_empty());
    let issues = lint("python script \"bad\npython query /* unfinished");
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0].code, "ST001");
    assert_eq!(issues[1].code, "ST002");
}
