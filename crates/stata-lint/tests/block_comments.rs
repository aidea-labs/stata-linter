use stata_lint::lint;

#[test]
fn only_quotes_outside_block_comments_trigger_string_diagnostics() {
    let source = "display /* \"\r\n/* \" */ 中文 */ \"open";
    let issues = lint(source);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].code, "ST001");
    assert_eq!(&source[issues[0].offset..], "\"open");
}

#[test]
fn unclosed_block_comment_reports_the_outer_opener() {
    let source = "display \"中文\" /* outer \"\n/* inner */";
    let issues = lint(source);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].code, "ST002");
    assert_eq!(issues[0].offset, "display \"中文\" ".len());
}
