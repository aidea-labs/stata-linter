use TokenKind::*;
use stata_syntax::{Span, Token, TokenKind, global_macros, lex, local_macros};

fn assert_tokens(source: &str, expected: &[(TokenKind, &str)]) {
    let tokens = lex(source);
    assert_eq!(tokens.len(), expected.len(), "{source:?}");
    let mut cursor = 0;
    for (token, &(kind, text)) in tokens.iter().zip(expected) {
        assert_eq!(token.kind, kind);
        assert_eq!(token.span.start, cursor);
        assert_eq!(&source[token.span.start..token.span.end], text);
        cursor = token.span.end;
    }
    assert_eq!(cursor, source.len());
}

fn assert_globals(source: &str, expected: &[(TokenKind, &str)]) {
    let mut cursor = 0;
    let expected: Vec<_> = expected
        .iter()
        .map(|&(kind, text)| {
            let start = cursor + source[cursor..].find(text).unwrap();
            cursor = start + text.len();
            Token {
                kind,
                span: Span { start, end: cursor },
            }
        })
        .collect();
    assert_eq!(global_macros(source), expected);
}

fn assert_locals(source: &str, expected: &[&str]) {
    let locals = local_macros(source);
    assert_eq!(locals.len(), expected.len(), "{source:?}");
    let mut cursor = 0;
    for (token, &text) in locals.iter().zip(expected) {
        let start = cursor + source[cursor..].find(text).unwrap();
        let end = start + text.len();
        assert_eq!(token.kind, LocalMacro);
        assert_eq!(token.span, Span { start, end });
        cursor = start + 1;
    }
}

#[test]
fn braced_globals_include_nested_local_references_only_within_the_braces() {
    let dynamic = "${abc`n'}";
    let nested = "${`变量`i''_`2'尾}";
    let source = format!("{dynamic}{nested}$plain`next'");
    assert_tokens(
        &source,
        &[
            (GlobalMacro, dynamic),
            (GlobalMacro, nested),
            (GlobalMacro, "$plain"),
            (LocalMacro, "`next'"),
        ],
    );
    assert_globals(
        &source,
        &[
            (GlobalMacro, dynamic),
            (GlobalMacro, nested),
            (GlobalMacro, "$plain"),
        ],
    );
    assert_locals(&source, &["`n'", "`变量`i''", "`i'", "`2'", "`next'"]);
}

#[test]
fn dynamic_globals_in_plain_and_compound_strings_keep_their_full_spans() {
    let plain = r#""${abc`n'}/${dir`j'`k'}""#;
    let compound = r#"`"内 ${文件`n'}"'"#;
    let source = format!("{plain}{compound}");
    assert_tokens(&source, &[(String, plain), (String, compound)]);
    assert_globals(
        &source,
        &[
            (GlobalMacro, "${abc`n'}"),
            (GlobalMacro, "${dir`j'`k'}"),
            (GlobalMacro, "${文件`n'}"),
        ],
    );
    assert_locals(&source, &["`n'", "`j'", "`k'", "`n'"]);
}

#[test]
fn missing_closing_braces_preserve_inner_locals_and_following_tokens() {
    let source = r#"${abc`n',"${path`i'"$next"#;
    assert_tokens(
        source,
        &[
            (UnterminatedGlobalMacro, "${abc`n'"),
            (Comma, ","),
            (String, r#""${path`i'""#),
            (GlobalMacro, "$next"),
        ],
    );
    assert_globals(
        source,
        &[
            (UnterminatedGlobalMacro, "${abc`n'"),
            (UnterminatedGlobalMacro, "${path`i'"),
            (GlobalMacro, "$next"),
        ],
    );
    assert_locals(source, &["`n'", "`i'"]);
}

#[test]
fn adjacent_globals_leave_suffixes_and_path_separators_intact() {
    let source = "前$路径${_dir2}后/$file.dta,$x${y}$z";
    assert_tokens(
        source,
        &[
            (Word, "前"),
            (GlobalMacro, "$路径"),
            (GlobalMacro, "${_dir2}"),
            (Word, "后"),
            (Operator, "/"),
            (GlobalMacro, "$file"),
            (Other, "."),
            (Word, "dta"),
            (Comma, ","),
            (GlobalMacro, "$x"),
            (GlobalMacro, "${y}"),
            (GlobalMacro, "$z"),
        ],
    );
    let globals: Vec<_> = lex(source)
        .into_iter()
        .filter(|t| t.kind == GlobalMacro)
        .collect();
    assert_eq!(global_macros(source), globals);
}

#[test]
fn strings_keep_their_boundaries_and_macro_queries_are_independent() {
    let plain = r#""${root}/$folder/`file'.dta""#;
    let compound = r#"`"外 $a `"内 ${b}$c"' // `name' ${open"'"#;
    let source = format!("{plain}{compound}`last'$end");
    assert_tokens(
        &source,
        &[
            (String, plain),
            (String, compound),
            (LocalMacro, "`last'"),
            (GlobalMacro, "$end"),
        ],
    );
    assert_globals(
        &source,
        &[
            (GlobalMacro, "${root}"),
            (GlobalMacro, "$folder"),
            (GlobalMacro, "$a"),
            (GlobalMacro, "${b}"),
            (GlobalMacro, "$c"),
            (UnterminatedGlobalMacro, "${open"),
            (GlobalMacro, "$end"),
        ],
    );
    assert_locals(&source, &["`file'", "`name'", "`last'"]);
}

#[test]
fn literal_dollars_and_escaped_references_are_ignored() {
    let source =
        r#"$ $1 $100 $* $. \$literal \${plain} "\$text \${text} \\$path" \\${dir} \\\$win"#;
    assert_globals(
        source,
        &[
            (GlobalMacro, "$path"),
            (GlobalMacro, "${dir}"),
            (GlobalMacro, "$win"),
        ],
    );
    assert_tokens(
        r#"\$name$"#,
        &[(Other, "\\"), (Other, "$"), (Word, "name"), (Other, "$")],
    );
}

#[test]
fn unterminated_braces_stop_before_the_next_token_or_line() {
    for newline in ["\n", "\r", "\r\n"] {
        let source = format!("${{bad,$ok ${{dir/file ${{x{newline}\"open $inside ${{end");
        assert_tokens(
            &source,
            &[
                (UnterminatedGlobalMacro, "${bad"),
                (Comma, ","),
                (GlobalMacro, "$ok"),
                (Whitespace, " "),
                (UnterminatedGlobalMacro, "${dir"),
                (Operator, "/"),
                (Word, "file"),
                (Whitespace, " "),
                (UnterminatedGlobalMacro, "${x"),
                (Newline, newline),
                (UnterminatedString, "\"open $inside ${end"),
            ],
        );
        assert_globals(
            &source,
            &[
                (UnterminatedGlobalMacro, "${bad"),
                (GlobalMacro, "$ok"),
                (UnterminatedGlobalMacro, "${dir"),
                (UnterminatedGlobalMacro, "${x"),
                (GlobalMacro, "$inside"),
                (UnterminatedGlobalMacro, "${end"),
            ],
        );
    }
    assert_tokens("${", &[(UnterminatedGlobalMacro, "${")]);
    assert_tokens("${eof", &[(UnterminatedGlobalMacro, "${eof")]);
}

#[test]
fn all_comment_forms_hide_global_references() {
    let source = r#"* $star ///
    "${continued}"
display $code /// $more
    * ${factor} // $line
${broken/* $outer /* $inner */ */$last /* $unfinished"#;
    assert_globals(
        source,
        &[
            (GlobalMacro, "$code"),
            (GlobalMacro, "${factor}"),
            (UnterminatedGlobalMacro, "${broken"),
            (GlobalMacro, "$last"),
        ],
    );
}
