use stata_syntax::{
    BraceBlocks, Span, brace_blocks, brace_blocks_from_commands, commands_from_tokens, lex,
};

fn analyze(source: &str, expected_depths: &[usize]) -> BraceBlocks {
    let tokens = lex(source);
    let commands = commands_from_tokens(&tokens);
    let result = brace_blocks_from_commands(source, &tokens, &commands);
    assert_eq!(result, brace_blocks(source));
    assert_eq!(result.command_depths, expected_depths, "{source:?}");
    for block in &result.blocks {
        let first = &commands[block.command_range.start];
        assert_eq!(&source[block.open.start..block.open.end], "{");
        assert!(first.span.start <= block.open.start && block.open.end <= first.span.end);
        if let Some(close) = block.close {
            let last = &commands[block.command_range.end - 1];
            assert_eq!(&source[close.start..close.end], "}");
            assert_eq!(last.span.start, close.start);
        }
    }
    result
}

#[test]
fn loops_and_branches_pair_in_opening_order_across_continuations() {
    let source = "forvalues i = 1/3 {\r\n\
                  while `i' > 0 /// condition\r\n {\r\n\
                  if 变量 {\r\ncount\r\n}\r\n\
                  else if other {\r\nlist\r\n}\r\n\
                  else {\r\nclear\r\n}\r\n}\r\n}\r\nsum";
    let result = analyze(source, &[0, 1, 2, 3, 2, 2, 3, 2, 2, 3, 2, 1, 0, 0]);
    let ranges: Vec<_> = result
        .blocks
        .iter()
        .map(|b| b.command_range.clone())
        .collect();
    assert_eq!(ranges, [0..13, 1..12, 2..5, 5..8, 8..11]);
    assert!(result.blocks.iter().all(|b| b.close.is_some()));
    assert!(result.unmatched_closing.is_empty());
}

#[test]
fn a_combined_close_and_open_keeps_the_sibling_at_the_same_depth() {
    let source = "qui {\nif x {\na\n} else {\nb\n}\n}";
    let result = analyze(source, &[0, 1, 2, 1, 2, 1, 0]);
    assert_eq!(result.blocks[1].command_range, 1..4);
    assert_eq!(result.blocks[2].command_range, 3..6);
}

#[test]
fn prefix_blocks_respect_semicolons_and_intervening_comments() {
    let source = "#delimit ;\ncapture noisily { /* } */\n; quietly: {;\n\
                  * } {; display \"};{\"; } /* { */ ; }; #delimit cr\nsum";
    let result = analyze(source, &[0, 0, 1, 2, 1, 0, 0, 0]);
    assert_eq!(result.blocks.len(), 2);
    assert_eq!(result.blocks[0].command_range, 1..6);
    assert_eq!(result.blocks[1].command_range, 2..5);
    assert!(result.unmatched_closing.is_empty());
}

#[test]
fn comments_strings_macros_and_inline_groups_do_not_form_blocks() {
    let source = r#"* {
// }
/* } /* { */ */
display "{"
display `"outer `"}"' {"'
display ${prefix`i'}
cap: local open {
glo close }
gen x = {a, b} + f({c}) /// {
    + 1 // }
display ${unfinished
display "{
/* }"#;
    let result = analyze(source, &[0; 8]);
    assert!(result.blocks.is_empty());
    assert!(result.unmatched_closing.is_empty());
}

#[test]
fn unmatched_braces_retain_byte_spans_and_never_underflow() {
    let source = "display 变量\n}\n}\ncap {\nforeach x in a b {\nlist\n}\nif ok {\ncount";
    let result = analyze(source, &[0, 0, 0, 0, 1, 2, 1, 1, 2]);
    let brace = |start| Span {
        start,
        end: start + 1,
    };
    let first = source.find('}').unwrap();
    assert_eq!(result.unmatched_closing, [brace(first), brace(first + 2)]);
    let unclosed: Vec<_> = result
        .blocks
        .iter()
        .filter(|b| b.close.is_none())
        .map(|b| (b.open, b.command_range.clone()))
        .collect();
    assert_eq!(
        unclosed,
        [
            (brace(source.find('{').unwrap()), 3..9),
            (brace(source.rfind('{').unwrap()), 7..9),
        ]
    );
    assert_eq!(
        result.blocks[1].close,
        Some(brace(source.rfind('}').unwrap()))
    );
}

#[test]
fn sample_foreach_wraps_only_the_commands_on_lines_twelve_and_thirteen() {
    let source = include_str!("fixtures/dirty.do");
    let line = |offset| source[..offset].matches('\n').count() + 1;
    let tokens = lex(source);
    let commands = commands_from_tokens(&tokens);
    let result = brace_blocks_from_commands(source, &tokens, &commands);
    assert_eq!(result.blocks.len(), 1);
    let block = &result.blocks[0];
    assert_eq!(
        (line(block.open.start), line(block.close.unwrap().start)),
        (11, 14)
    );
    assert_eq!(
        &result.command_depths[block.command_range.clone()],
        &[0, 1, 1, 0]
    );
    let nested: Vec<_> = commands
        .iter()
        .zip(result.command_depths)
        .filter(|(_, depth)| *depth > 0)
        .map(|(cmd, _)| line(cmd.span.start))
        .collect();
    assert_eq!(nested, [12, 13]);
}
