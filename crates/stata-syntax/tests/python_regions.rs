use stata_syntax::{
    Span, TokenKind, brace_blocks, commands, commands_from_tokens, global_macros, lex,
    local_macros, mata_regions, program_blocks, python_regions,
};

fn text(source: &str, span: Span) -> &str {
    &source[span.start..span.end]
}

fn assert_regions(source: &str, expected: &[(TokenKind, &str)]) {
    let tokens = lex(source);
    let mut cursor = 0;
    for token in &tokens {
        assert_eq!(token.span.start, cursor);
        assert!(!text(source, token.span).is_empty());
        cursor = token.span.end;
    }
    assert_eq!(cursor, source.len());
    let regions = python_regions(source);
    assert_eq!(
        regions,
        tokens
            .into_iter()
            .filter(|t| t.kind.is_python())
            .collect::<Vec<_>>()
    );
    let actual: Vec<_> = regions
        .iter()
        .map(|t| (t.kind, text(source, t.span)))
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn blocks_preserve_indentation_and_ignore_python_strings_and_comments() {
    for newline in ["\n", "\r", "\r\n"] {
        for opener in ["python", "python:", "python /* label */ : // heading"] {
            let block = [
                opener,
                "def 函数(x):",
                "\treturn {'key': x // 2}  # end \"\"\"",
                "    # end",
                "    #delimit ;",
                "    s = r'''`ignored' $hidden",
                "end",
                "  '''",
                "    t = \"\"\"escaped \\\"\"\"",
                "    end",
                "\"\"\"",
                "    end(1)",
                "    ending",
                "    end = 2",
                "    x = end",
                "    program fake",
                "    mata:",
                "    }",
                "\tend",
            ]
            .join(newline);
            let source = format!("if ok {{{newline}  {block} // done{newline}count{newline}}}");
            assert_regions(&source, &[(TokenKind::PythonBlock, &block)]);
            assert!(global_macros(&source).is_empty());
            assert!(local_macros(&source).is_empty());
            assert!(mata_regions(&source).is_empty());
            assert!(program_blocks(&source).blocks.is_empty());
            let braces = brace_blocks(&source);
            assert_eq!(braces.command_depths, [0, 1, 1, 0]);
            assert!(braces.unmatched_closing.is_empty());
            assert_eq!(text(&source, commands(&source)[2].span), "count");
        }
    }
}

#[test]
fn inline_python_keeps_the_stata_prefix_and_stops_before_the_program_end() {
    let inline = "python: a = 9 // 2; print(\"`x' $y\", a) # if in 1, opt { ///";
    let source = format!("program real\ncap noi: {inline}\nend\ndisplay `outside' $visible");
    assert_regions(&source, &[(TokenKind::PythonInline, inline)]);
    let tokens = lex(&source);
    let commands = commands_from_tokens(&tokens);
    let command = &commands[1];
    let head = command.head(&source, &tokens).unwrap();
    assert_eq!(text(&source, head.name), "python");
    assert_eq!(head.prefixes.len(), 2);
    assert!(command.arguments(&source, &tokens).is_none());
    assert!(command.if_qualifier(&source, &tokens).is_none());
    assert!(command.in_qualifier(&source, &tokens).is_none());
    assert!(command.weight_qualifier(&source, &tokens).is_none());
    assert!(command.options(&source, &tokens).is_none());
    assert_eq!(
        program_blocks(&source).blocks[0].close,
        Some(commands[2].span)
    );
    for (references, expected) in [
        (local_macros(&source), "`outside'"),
        (global_macros(&source), "$visible"),
    ] {
        assert_eq!(references.len(), 1);
        assert_eq!(text(&source, references[0].span), expected);
    }
}

#[test]
fn management_commands_and_nonliteral_heads_stay_in_stata() {
    let source = r#"* python:
// python
/* python: */
display "python:"
local name python
display ///
    python:
python_name
python`suffix'
python$extension
python query
python /// search
  search
python set exec "python3"
python describe, all
python drop x
python clear
python which sys
mata: python
qui python /* note */ script "file.py", args(`x' $y)"#;
    assert_regions(source, &[]);
    let tokens = lex(source);
    let commands = commands_from_tokens(&tokens);
    let command = commands.last().unwrap();
    assert_eq!(
        text(source, command.head(source, &tokens).unwrap().name),
        "python"
    );
    assert_eq!(
        text(source, command.arguments(source, &tokens).unwrap()),
        "script \"file.py\""
    );
    let options = command.options(source, &tokens).unwrap();
    assert_eq!(text(source, options.items[0].argument.unwrap()), "`x' $y");
}

#[test]
fn semicolon_mode_resumes_after_either_form_of_end() {
    let inline = r#"python: print("a\";b", 'c\';d', 9 // 2)"#;
    let block = "python:;\n x = '; end;'\n # ; end; '''\n end";
    for close in [";", ""] {
        let source =
            format!("#delimit ;\n{inline}; {block}{close}\ndisplay\n 2; count; #delimit cr\nlist");
        assert_regions(
            &source,
            &[
                (TokenKind::PythonInline, inline),
                (TokenKind::PythonBlock, block),
            ],
        );
        let commands = commands(&source);
        assert_eq!(commands.len(), 7);
        assert_eq!(text(&source, commands[3].span), "display\n 2;");
        assert_eq!(text(&source, commands[4].span), "count;");
        assert_eq!(text(&source, commands[6].span), "list");
    }
}

#[test]
fn empty_and_unterminated_blocks_preserve_their_exact_extent() {
    assert_regions("python:\nend", &[(TokenKind::PythonBlock, "python:\nend")]);
    for block in [
        "python",
        "python:\n",
        "python\r\n  x = '''\nend\n",
        "python:\n # end\n}",
    ] {
        let source = format!("display 变量\n  {block}");
        assert_regions(&source, &[(TokenKind::UnterminatedPythonBlock, block)]);
        assert_eq!(commands(&source).len(), 2);
        assert!(brace_blocks(&source).unmatched_closing.is_empty());
    }
}
