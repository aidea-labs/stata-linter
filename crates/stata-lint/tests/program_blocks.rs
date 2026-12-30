use stata_lint::{Severity, lint};

#[test]
fn unclosed_programs_report_once_at_each_keyword_in_source_order() {
    let source = "di ]\r\ncap noi: prog /* note */ def ///\r\n  估计, eclass\r\n\
                  if x {\nprogram inner\nend\npr define list\ndi \"unfinished";
    let actual: Vec<_> = lint(source)
        .iter()
        .map(|d| (d.offset, d.severity, d.code))
        .collect();
    assert_eq!(
        actual,
        [
            (source.find(']').unwrap(), Severity::Error, "ST004"),
            (source.find("prog").unwrap(), Severity::Error, "ST008"),
            (source.find('{').unwrap(), Severity::Error, "ST006"),
            (source.find("pr define").unwrap(), Severity::Error, "ST008"),
            (source.find('"').unwrap(), Severity::Warning, "ST001"),
        ]
    );
}

#[test]
fn only_a_standalone_stata_end_closes_the_program() {
    let source = r#"* program hidden
display "program fake"
program real
    * end
    /* end */
    display `"end"' // end
    display ///
        end
    end arg
    qui end
    mata:
        x = "end"
    end
    python:
        print("end")
    end"#;
    let issues = lint(source);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].code, "ST008");
    assert_eq!(issues[0].offset, source.find("program real").unwrap());
    assert!(lint(&format!("{source}\nend // done")).is_empty());
}

#[test]
fn management_commands_and_plugins_need_no_end() {
    let source = "end\ncapture program drop _all\nprogram list\npr l\nprog dir\npr di\n\
                  program plugin\nprogram foo, plugin using(foo)\npr bar, plug";
    assert!(lint(source).is_empty());
}
