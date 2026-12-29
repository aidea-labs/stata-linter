use stata_syntax::{
    Span, TokenKind, brace_blocks, commands, commands_from_tokens, global_macros, lex,
    local_macros, mata_regions, program_blocks,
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
    let regions = mata_regions(source);
    assert_eq!(
        regions,
        tokens
            .into_iter()
            .filter(|t| t.kind.is_mata())
            .collect::<Vec<_>>()
    );
    let actual: Vec<_> = regions
        .iter()
        .map(|t| (t.kind, text(source, t.span)))
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn blocks_preserve_source_and_only_a_standalone_end_closes_them() {
    for newline in ["\n", "\r", "\r\n"] {
        for opener in ["mata", "mata:", "mata /* label */ : // heading"] {
            let block = [
                opener,
                "  void 函数() {",
                "  /* comment",
                "     end",
                "     /* nested */ */",
                "  // end",
                "  \"end\"",
                "  end(1)",
                "  ending",
                "  x = end",
                "  end = 2",
                "  program fake",
                "  #delimit ;",
                "  }",
                "  }",
                "  end",
            ]
            .join(newline);
            let source = format!("if ok {{{newline}  {block} // done{newline}count{newline}}}");
            assert_regions(&source, &[(TokenKind::MataBlock, &block)]);
            let braces = brace_blocks(&source);
            assert_eq!(braces.command_depths, [0, 1, 1, 0]);
            assert_eq!(braces.blocks.len(), 1);
            assert!(braces.unmatched_closing.is_empty());
            assert!(program_blocks(&source).blocks.is_empty());
            assert_eq!(text(&source, commands(&source)[2].span), "count");
        }
    }
}

#[test]
fn inline_mata_keeps_stata_prefixes_and_does_not_consume_program_end() {
    let inline = "mata: f(\"`ignored' $hidden\", 1) if x in 1, opt {";
    let source = format!("program real\ncap noi: {inline}\nmata 2*3\nend\ndisplay `x' $y");
    assert_regions(
        &source,
        &[
            (TokenKind::MataInline, inline),
            (TokenKind::MataInline, "mata 2*3"),
        ],
    );
    let tokens = lex(&source);
    let commands = commands_from_tokens(&tokens);
    let command = &commands[1];
    let head = command.head(&source, &tokens).unwrap();
    assert_eq!(text(&source, head.name), "mata");
    assert_eq!(head.prefixes.len(), 2);
    assert!(command.arguments(&source, &tokens).is_none());
    assert!(command.if_qualifier(&source, &tokens).is_none());
    assert!(command.in_qualifier(&source, &tokens).is_none());
    assert!(command.options(&source, &tokens).is_none());
    let programs = program_blocks(&source);
    assert_eq!(programs.command_depths, [0, 1, 1, 0, 0]);
    assert_eq!(programs.blocks[0].close, Some(commands[3].span));
    for (tokens, expected) in [
        (local_macros(&source), "`x'"),
        (global_macros(&source), "$y"),
    ] {
        assert_eq!(tokens.len(), 1);
        assert_eq!(text(&source, tokens[0].span), expected);
    }
}

#[test]
fn only_a_literal_command_head_opens_mata() {
    let source = r#"* mata:
// mata
/* mata: */
display "mata:"
local name mata
display ///
    mata:
matalabel
mata`suffix'
mata describe
count"#;
    assert_regions(source, &[(TokenKind::MataInline, "mata describe")]);
    assert_eq!(text(source, commands(source).last().unwrap().span), "count");
}

#[test]
fn semicolon_mode_ignores_quoted_and_commented_separators() {
    let inline = "mata: f(\";\") /* ; */";
    let block = "mata;\n x = \"; end;\"\n /* end; */ end";
    let source = format!("#delimit ;\n{inline}; {block}; count; #delimit cr\nlist");
    assert_regions(
        &source,
        &[
            (TokenKind::MataInline, inline),
            (TokenKind::MataBlock, block),
        ],
    );
    let commands = commands(&source);
    assert_eq!(commands.len(), 6);
    assert_eq!(text(&source, commands[3].span), "count;");
    assert_eq!(text(&source, commands[5].span), "list");
}

#[test]
fn a_bare_end_restores_the_outer_semicolon_mode() {
    let source = "#delimit ;\nmata:;\nx = 1\nend\ndisplay\n  2; count;";
    let commands = commands(source);
    assert_eq!(commands.len(), 4);
    assert_eq!(text(source, commands[1].span), "mata:;\nx = 1\nend");
    assert_eq!(text(source, commands[2].span), "display\n  2;");
}

#[test]
fn empty_and_unclosed_blocks_preserve_their_exact_extent() {
    assert_regions("mata:\nend", &[(TokenKind::MataBlock, "mata:\nend")]);
    for block in ["mata", "mata:\n", "mata\r\n  x = \"foo\n{\n  /* open"] {
        let source = format!("display 变量\n  {block}");
        assert_regions(&source, &[(TokenKind::UnterminatedMataBlock, block)]);
        assert_eq!(commands(&source).len(), 2);
        assert!(brace_blocks(&source).blocks.is_empty());
    }
}
