use stata_lint::lint;

#[test]
fn only_code_after_a_continued_star_comment_triggers_a_diagnostic() {
    let source = "* 注释 /// \"\r\nmore ///\n  \"ignored\rdisplay 2 ///\n * 3 \"open";
    let issues = lint(source);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].code, "ST001");
    assert_eq!(&source[issues[0].offset..], "\"open");
}

#[test]
fn non_continuations_do_not_hide_the_following_code() {
    for comment in [
        "* text // ///",
        "* file:///tmp",
        "* \"quoted /// text\"",
        "* ///\n",
    ] {
        let source = format!("{comment}\ndisplay \"open");
        let issues = lint(&source);
        assert_eq!(issues.len(), 1, "{comment:?}");
        assert_eq!(issues[0].code, "ST001");
        assert_eq!(&source[issues[0].offset..], "\"open");
    }
}
