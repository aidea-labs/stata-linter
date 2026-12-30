use stata_lint::{Severity, lint, lint_with_style};

fn check_edits(source: &str, expected: &str) {
    assert!(lint(source).is_empty(), "{source:?}");
    let mut fixed = source.to_owned();
    let mut limit = source.len();
    for finding in lint_with_style(source).into_iter().rev() {
        let issue = finding.diagnostic;
        let edit = finding.edit.unwrap();
        let span = edit.span;
        assert_eq!(issue.severity, Severity::Style);
        assert_eq!(issue.offset, span.start);
        assert!(span.start < limit && span.end <= limit, "{issue:?}");
        if issue.code == "ST018" {
            assert!(span.start < span.end);
            assert!(
                source[span.start..span.end]
                    .bytes()
                    .all(|b| matches!(b, b' ' | b'\t'))
            );
            assert!(span.end == source.len() || source[span.end..].starts_with(['\r', '\n']));
            assert!(edit.replacement.is_empty());
        }
        fixed.replace_range(span.start..span.end, &edit.replacement);
        limit = span.start;
    }
    assert_eq!(fixed, expected);
    assert!(lint_with_style(&fixed).is_empty(), "{fixed:?}");
}

#[test]
fn ascii_suffixes_use_original_utf8_bytes_and_preserve_line_endings() {
    for newline in ["\n", "\r\n", "\r"] {
        let source = format!("di 变量 \t{newline} \t{newline}list x  \t");
        let n = newline.len();
        let edits: Vec<_> = lint_with_style(&source)
            .into_iter()
            .map(|finding| {
                assert_eq!(finding.diagnostic.code, "ST018");
                let span = finding.edit.unwrap().span;
                span.start..span.end
            })
            .collect();
        assert_eq!(edits, [9..11, 11 + n..13 + n, 19 + 2 * n..22 + 2 * n]);
        check_edits(&source, &format!("di 变量{newline}{newline}list x"));
        check_edits(&format!("\t {newline}"), newline);
    }
    check_edits(" \t", "");
    check_edits("list x  \t", "list x");
    check_edits(
        "di 1 \u{a0} \t\r\ncount\u{3000}\n",
        "di 1 \u{a0}\r\ncount\u{3000}\n",
    );
}

#[test]
fn only_whitespace_outside_quoted_text_and_comments_is_removed() {
    let source = "* keep \t/// \t\ncontinued \t\n// comment  \r\ndi 1 /// \t\n    + 2 // note \t\n\
                  di \"a \t\" `\"b \t\"' \t\n/* a  \r\nb \t*/ \n#d ;\ndi \"first \t\nlast\";\t\n#d cr";
    let expected = source
        .replace("\"' \t\n", "\"'\n")
        .replace("*/ \n", "*/\n")
        .replace(";\t\n", ";\n");
    check_edits(source, &expected);
    for broken in [
        "di \"unfinished  \n",
        "di `\"unfinished\t",
        "/* note \t\r\n \t",
    ] {
        assert!(lint_with_style(broken).iter().all(|f| f.edit.is_none()));
    }
}

#[test]
fn literal_macro_values_remain_intact_through_the_last_word() {
    let source = "cap: loc name`i' a  b  \nqui glo text a ///\nsecond \t\n\
                  ret loc name stored  \nc_local x raw \t\nversion 18: local x raw \t\n\
                  #d ;\nlocal msg first \t\r\nsecond  \n; \t\n#d cr\nlocal msg word;  \nlocal x = 1 \t";
    let expected = source.replace("; \t\n", ";\n");
    check_edits(source, expected.trim_end());
}

#[test]
fn input_rows_and_embedded_code_are_opaque() {
    let source = "input str20 x\nvalue  \n \t\nend\nqui mata: a = 1 \t\n\
                  mata:\n x = 1  \nend\npython: print(1) \t\npython:\nprint(1)  \nend\ncount  ";
    check_edits(source, source.trim_end());
    for source in [
        "input str10 s\nrow \t",
        "python:\nprint(1)  ",
        "mata:\nx = 1\t",
    ] {
        check_edits(source, source);
    }
}

#[test]
fn edits_do_not_overlap_indentation_commas_or_expression_spacing() {
    check_edits(
        "  gen  变量=f(a,b)+1 \t\r\nreg  y ,  /// keep  \n\trobust  \r",
        "gen 变量 = f(a, b) + 1\r\nreg y, /// keep  \n    robust\r",
    );
}
