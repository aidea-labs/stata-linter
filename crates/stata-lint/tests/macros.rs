use stata_lint::{Severity, lint};

#[test]
fn unclosed_names_report_once_at_their_openers() {
    for (reference, code, opener) in [
        ("`name", "ST009", "`name"),
        ("`1", "ST009", "`1"),
        ("`*", "ST009", "`*"),
        ("`pre`i'", "ST009", "`pre"),
        ("``name", "ST009", "``"),
        ("`open$next", "ST009", "`open"),
        ("${", "ST010", "${"),
        ("${open${next}", "ST010", "${open"),
        ("${path`i'", "ST010", "${"),
        ("${path`i", "ST010", "${"),
        ("${path`i}", "ST009", "`i"),
        ("${路径`a'`b`i'}", "ST009", "`b"),
    ] {
        let source = format!("di 中文 {reference}");
        let issues = lint(&source);
        assert_eq!(issues.len(), 1, "{source:?} {issues:?}");
        let issue = &issues[0];
        assert_eq!(issue.severity, Severity::Error);
        assert_eq!(issue.code, code, "{source:?}");
        assert_eq!(issue.offset, source.find(opener).unwrap(), "{source:?}");
    }
}

#[test]
fn nested_adjacent_and_computed_references_are_valid() {
    let source = r#"di `v``i''_`2'尾'`next'`*'`0'$a${b}${路径`j'`k'}$c
di `=`value'+1' `: word 1 of `list'' `=sqrt(${n})'
di `prefix`=`i'+1'' ${prefix`=2'} `name`: word 1 of `list'''
di `prefix${suffix}' ${prefix${suffix}} ${a${b${c}}}
di `look`r(name)'' ${base`macval(name)'}
di `++i' `i++' `--i' `i--' `macval(name)'
di `r(varlist)' `e(cmd)' `s(macros)' `c(current_date)'"#;
    assert!(lint(source).is_empty(), "{:?}", lint(source));
}

#[test]
fn comments_strings_escapes_and_embedded_code_hide_macro_like_text() {
    let source = r#"* `star ${star ///
    `continued ${continued
di \`literal \${plain \`a' \${b} $ $1 $100
di \${
di "`text ${text" `"outer `"inner `name"' ${path"'
di 1 /// `ignored ${ignored
    + 2 /* `open /* ${nested */ */ // `line ${line
mata: `hidden ${hidden
python: `hidden ${hidden"#;
    assert!(lint(source).is_empty(), "{:?}", lint(source));
}

#[test]
fn diagnostics_recover_at_token_and_command_boundaries() {
    for newline in ["\n", "\r\n", "\r"] {
        let source = [
            r#"di `ok'`bad,${valid} ${open/file `x'"#,
            r#"di `next' ${ok} // `ignored"#,
            r#"di \\`active \\${active"#,
            "#delimit ;",
            "di ${broken; di `last; di ];",
        ]
        .join(newline);
        let actual: Vec<_> = lint(&source)
            .iter()
            .map(|issue| (issue.code, issue.offset))
            .collect();
        assert_eq!(
            actual,
            [
                ("ST009", source.find("`bad").unwrap()),
                ("ST010", source.find("${open").unwrap()),
                ("ST009", source.find("`active").unwrap()),
                ("ST010", source.find("${active").unwrap()),
                ("ST010", source.find("${broken").unwrap()),
                ("ST009", source.find("`last").unwrap()),
                ("ST004", source.find(']').unwrap()),
            ],
            "{newline:?}"
        );
    }
}
