use stata_lint::{Severity, lint};

#[test]
fn unmatched_block_braces_are_reported_once_in_source_order() {
    let source = "di 变量\r\n  }\r\n} else {\r\nif x {\r\n}\r\ndi ]\r\nqui {\r\ndi \"unfinished";
    let actual: Vec<_> = lint(source)
        .iter()
        .map(|d| (d.offset, d.severity, d.code))
        .collect();
    assert_eq!(
        actual,
        [
            (source.find('}').unwrap(), Severity::Error, "ST007"),
            (source.find("} else").unwrap(), Severity::Error, "ST007"),
            (source.find('{').unwrap(), Severity::Error, "ST006"),
            (source.find(']').unwrap(), Severity::Error, "ST004"),
            (source.rfind('{').unwrap(), Severity::Error, "ST006"),
            (source.find('"').unwrap(), Severity::Warning, "ST001"),
        ]
    );
}

#[test]
fn nested_blocks_ignore_nonstructural_braces() {
    let source = r#"quietly {
    if x /// }
        { /* } */
        display "{" `"outer `"{"'"' // {
        cap: local open {
        glo text {
        display ${prefix`i'}
    } else {
        * }
        mata: {
        python: obj = {
    }
    mata
        if (x) {
    end
    python:
        obj = {
    end
}
#delimit ;
capture {; if y {; local text {; }; };
#delimit cr
"#;
    assert!(lint(source).is_empty());
}
