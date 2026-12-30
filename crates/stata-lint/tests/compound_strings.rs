use stata_lint::lint;

#[test]
fn report_the_outer_opener_and_keep_checking_subsequent_lines() {
    let source = "display 中文 `\"outer `\"inner\"' /*\r\ndisplay `\"valid \"quote\"\"' \"open\n/*";
    let issues = lint(source);
    assert_eq!(issues.len(), 3);
    assert_eq!(issues[0].code, "ST001");
    assert_eq!(issues[0].offset, "display 中文 ".len());
    assert_eq!(issues[1].code, "ST001");
    assert_eq!(&source[issues[1].offset..], "\"open\n/*");
    assert_eq!(issues[2].code, "ST002");
    assert_eq!(issues[2].offset, source.len() - 2);
}

#[test]
fn star_comment_continuation_only_uses_slashes_outside_compound_quotes() {
    let source = r#"* `"outer `"inner /// hidden"' end"'
display "first
* `"literal " // hidden"' ///
display "ignored
display "last"#;
    let issues = lint(source);
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0].offset, source.find("\"first").unwrap());
    assert_eq!(issues[1].offset, source.find("\"last").unwrap());
}
