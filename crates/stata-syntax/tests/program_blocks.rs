use stata_syntax::{
    ProgramBlocks, Span, brace_blocks, commands_from_tokens, lex, program_blocks,
    program_blocks_from_commands,
};

fn text(source: &str, span: Span) -> &str {
    &source[span.start..span.end]
}

fn analyze(source: &str, depths: &[usize]) -> ProgramBlocks {
    let tokens = lex(source);
    let commands = commands_from_tokens(&tokens);
    let result = program_blocks_from_commands(source, &tokens, &commands);
    assert_eq!(result, program_blocks(source));
    assert_eq!(result.command_depths, depths, "{source:?}");
    for block in &result.blocks {
        let first = &commands[block.command_range.start];
        assert!(first.span.start <= block.open.start && block.open.end <= first.span.end);
        assert_eq!(block.open.end, block.name.end);
        if let Some(close) = block.close {
            assert_eq!(text(source, close), "end");
            assert_eq!(
                commands[block.command_range.end - 1].span.start,
                close.start
            );
        } else {
            assert_eq!(block.command_range.end, commands.len());
        }
    }
    result
}

#[test]
fn definitions_preserve_source_and_add_to_brace_depths() {
    let open = "prog /* note */ def /// name\r\n  估计_2";
    let source = format!(
        "display 变量\r\ncap noi: {open}, eclass byable(recall, noheader)\r\n\
         foreach x in a b {{\r\nif ok {{\r\nsum\r\n}} else {{\r\ncount\r\n}}\r\n}}\r\n\
         end // 结束\r\nprogram next\r\nend"
    );
    let result = analyze(&source, &[0, 0, 1, 2, 3, 2, 3, 2, 1, 0, 0, 0]);
    assert_eq!(result.blocks.len(), 2);
    let first = &result.blocks[0];
    assert_eq!(text(&source, first.open), open);
    assert_eq!(text(&source, first.name), "估计_2");
    assert_eq!(first.command_range, 1..10);
    assert_eq!(first.close.unwrap().start, source.find("end //").unwrap());
    assert_eq!(text(&source, result.blocks[1].open), "program next");
    assert_eq!(result.blocks[1].command_range, 10..12);
    assert_eq!(
        brace_blocks(&source).command_depths,
        [0, 0, 0, 1, 2, 1, 2, 1, 0, 0, 0, 0]
    );
}

#[test]
fn abbreviations_and_explicit_management_names_are_definitions() {
    for pr in 2..="program".len() {
        for de in 2..="define".len() {
            let source = format!(
                "qui: {} {} _run\ncount\nend",
                &"program"[..pr],
                &"define"[..de]
            );
            let result = analyze(&source, &[0, 1, 0]);
            assert_eq!(text(&source, result.blocks[0].name), "_run");
        }
    }
    for name in ["list", "dir", "drop", "define", "plugin"] {
        let source = format!("program define {name}\ncount\nend");
        let result = analyze(&source, &[0, 1, 0]);
        assert_eq!(text(&source, result.blocks[0].name), name);
    }
}

#[test]
fn management_commands_plugins_and_incomplete_names_do_not_open_blocks() {
    for command in [
        "capture program drop _all",
        "prog list x",
        "pr lis",
        "pr li",
        "pr l",
        "program dir",
        "pro di",
        "program plugin",
        "program foo, plugin using(foo)",
        "pr foo, plug",
        "program",
        "program define",
        "pr de, rclass",
        "pr 23",
        "p foo",
        "programs bar",
        "program `name'",
        "prog`suffix' name",
        "program def name$tail",
        "program foo bar",
    ] {
        let source = format!("{command}\ncount\nend");
        assert!(analyze(&source, &[0, 0, 0]).blocks.is_empty(), "{source:?}");
    }
}

#[test]
fn comments_strings_and_non_standalone_end_do_not_change_depth() {
    let source = r#"* program ignored
// program other
/* program hidden */
display "program define fake"
program real
* end
display `"nested `"end"' string"'
local text end
/* end */ display "end" // end
end arg
end`suffix'
qui end
display /// end
    end
end
count"#;
    let result = analyze(source, &[0, 0, 1, 1, 1, 1, 1, 1, 1, 0, 0]);
    assert_eq!(result.blocks.len(), 1);
    assert_eq!(result.blocks[0].command_range, 1..10);
}

#[test]
fn semicolon_delimiters_allow_programs_inside_braces() {
    let source = "#delimit ;\nqui {; pr\n run, properties(plugin); display \"end;\";\n\
                  end /* ; */ ; }; #delimit cr\nsum";
    let result = analyze(source, &[0, 0, 1, 2, 1, 0, 0, 0]);
    assert_eq!(result.blocks.len(), 1);
    assert_eq!(text(source, result.blocks[0].open), "pr\n run");
    assert_eq!(result.blocks[0].command_range, 2..5);
}

#[test]
fn unrelated_ends_do_not_underflow_and_unclosed_definitions_reach_eof() {
    let source = "end\nprogram outer\nif ok {\nprog inner\ncount\nend\n}\npr last\nsum";
    let result = analyze(source, &[0, 0, 1, 2, 3, 2, 1, 1, 2]);
    assert_eq!(result.blocks.len(), 3);
    assert_eq!(result.blocks[1].command_range, 3..6);
    let unclosed: Vec<_> = result
        .blocks
        .iter()
        .filter(|b| b.close.is_none())
        .map(|b| (text(source, b.name), b.command_range.clone()))
        .collect();
    assert_eq!(unclosed, [("outer", 1..9), ("last", 7..9)]);
}
