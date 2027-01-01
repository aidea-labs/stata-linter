use stata_fmt::{FormatError, IndentWidth, format, format_with_indent_width};
use stata_lint::{Severity, lint, lint_with_indent_width, lint_with_style};

#[test]
fn explicit_width_rechecks_nested_blocks_continuations_and_standalone_terminators() {
    let source = "#delimit ;\nprogram p;\nif ok {;\nreg y\nx\n;\n};\nend;";
    let expected = "#delimit ;\nprogram p;\n  if ok {;\n    reg y\n      x\n    ;\n  };\nend;";
    let width = IndentWidth::new(2).unwrap();
    let formatted = format_with_indent_width(source, width).unwrap();
    assert_eq!(formatted, expected);
    assert_eq!(
        format_with_indent_width(&formatted, width).unwrap(),
        formatted
    );
    assert!(lint_with_indent_width(&formatted, width).is_empty());
    assert_ne!(format(source).unwrap(), formatted);
}

fn check(source: &str, expected: &str) {
    let output = format(source).unwrap();
    assert_eq!(output, expected);
    assert_eq!(format(&output).unwrap(), output);
    assert!(lint_with_style(&output).iter().all(|f| f.edit.is_none()));
}

#[test]
fn format_markers_preserve_all_whitespace_and_allow_blocks_to_cross_boundaries() {
    let locked = concat!(
        "\t// fmt: off  \r\n  if  ok {\r  gen   价格=f(a ,b)+2 \t\n \n\t\n\n",
        "reg  y  /// keep\n x ,robust\n// fmt: off\n  di  2\n// fmt: on\n",
        "  list  x // fmt: on\n  di  3\r\n  // fmt: on\t\r"
    );
    check(
        &format!("  clear  \n{locked}gen  x=2\n  }}\n// fmt: off\n  list  x\n// fmt: on"),
        &format!("clear\n{locked}    gen x = 2\n}}\n// fmt: off\n  list  x\n// fmt: on"),
    );
    check(
        "  list  x\r\n// fmt: off\r\n  gen  y=1  ",
        "list x\r\n// fmt: off\r\n  gen  y=1  ",
    );
    check(
        "#d ;\n  reg  y\n// fmt: off\n   x  z   \n// fmt: on\n  ,robust;\n#d cr",
        "#d ;\nreg y\n// fmt: off\n   x  z   \n// fmt: on\n    , robust;\n#d cr",
    );
    let source = "  clear\n// fmt: off\n  di  ]\n// fmt: on";
    assert!(matches!(format(source), Err(FormatError::Syntax(_))));
}

#[test]
fn combines_all_whitespace_rules_on_original_utf8_offsets() {
    let source = "  program  define 示例\nif x>0 {\n\tgen   价格=f(a ,b)+2 \t\n \n\t\n\nreg  y  /// keep  this\n x ,robust\n  }\n  end  ";
    let expected = "program define 示例\n    if x > 0 {\n        gen 价格 = f(a, b) + 2\n\n        reg y /// keep  this\n            x, robust\n    }\nend";
    for newline in ["\n", "\r\n", "\r"] {
        check(
            &source.replace('\n', newline),
            &expected.replace('\n', newline),
        );
    }
}

#[test]
fn mixed_newlines_and_end_of_file_are_preserved() {
    check(
        "  di  1 \r\n  list  x\r  sum   y\n",
        "di 1\r\nlist x\rsum y\n",
    );
    check("clear\r \t\nlist", "clear\r \t\nlist");
    check("clear\r\n\r\n\r\n\r\n  list", "clear\r\n\r\nlist");
    check(" \t", "");
    for source in [
        "",
        "\n",
        "\r\n",
        "clear",
        "clear\n",
        "clear\r\n\r\n",
        "di \u{a0}1",
    ] {
        check(source, source);
    }
}

#[test]
fn comments_strings_data_and_embedded_code_remain_byte_identical() {
    let opaque = concat!(
        "  * note   here  ///\ncontinued   comment\n",
        "// tabs and  spaces  \n/* outer  \n    /* inner  */   */\n",
        "di \"a  , b\" `\"outer  \"inner\"  \"'  //  preserve\n",
        "input str30 text\n    1,2  3  \n\n\"oops\nend\n",
        "qui  mata: x=1+2  \nmata:\n  x   =  f(1,2)\nend\n",
        "python: print(1,2)\npython:\n    if a==1:\n        print(\"x   y\")\nend"
    );
    check(
        &format!("  clear  \n{opaque}\n  sum  y,detail\n"),
        &format!("clear\n{opaque}\nsum y, detail\n"),
    );
}

#[test]
fn macro_values_and_ambiguous_text_are_not_rewritten() {
    for text in [
        "local cmd gen   x=a+b  if x==1,foo \t",
        "cap: loc opts`i' title(x,y) ///\n  first,second   third",
        "global msg a,b  c\t",
        "return local msg a,b  c",
        "eret loc title first,second",
        "c_local msg a,b",
        "version 18: local label one,two",
        "label variable x Name,First",
        "shell echo first,second ///\n   a  b",
        "scatter y x, title(First,Last  (in  USD)) note(a,b)",
        "di %9,2f x",
        "di x//a,b  c",
        "di `=f(1,2)'",
        "`cmd'  x,y  ",
        "qui foo`suffix' a,b \t",
        "#d ;\nlocal msg first,second \r\n \tthird  \n   ;\n#d cr",
        "#d ;\nscatter y x, title(First,Last \n  Details  here);\n#d cr",
    ] {
        check(
            &format!("{text}\n  gen  ok=x+1"),
            &format!("{text}\ngen ok = x + 1"),
        );
    }
}

#[test]
fn raw_arguments_stop_at_the_command_terminator() {
    for command in [
        "if _rc select_city New   York,NY",
        "reghdfe  y  x,absorb(id)",
        "select_city,one,two\u{a0}  ",
        "cap prog def test\n    di \"`0'\"\nend\ntest  New   York if price>0,NY",
        "#d ;\nby id: select_city  New   York,NY\n \t \n   ; reg y, robust;\n#d cr",
    ] {
        assert!(lint_with_style(command).is_empty(), "{command:?}");
        check(
            &format!("  {command}\n  gen  x=y+1"),
            &format!("{command}\ngen x = y + 1"),
        );
    }
}

#[test]
fn semicolon_commands_and_expression_contexts_keep_their_meaning() {
    let source = "#delimit ;\n  if x>=-1 {;\nreg y i.g##c.x v1-v9 w*\n if y[_n-1]<2 in 1/10 [pw=w*2] ,vce(robust)\n  ;\n};\n#delimit cr\n  local  a=-2.1e-3";
    let expected = "#delimit ;\nif x >= -1 {;\n    reg y i.g##c.x v1-v9 w*\n        if y[_n - 1] < 2 in 1/10 [pw=w*2], vce(robust)\n    ;\n};\n#delimit cr\nlocal a = -2.1e-3";
    check(source, expected);
}

#[test]
fn sample_formats_and_retains_its_quote_warning() {
    let source = include_str!("fixtures/dirty.do");
    let output = format(source).unwrap();
    assert!(output.contains("gen double price_k = price / 1000"));
    assert!(output.contains("    quietly summarize `var', detail"));
    assert!(output.contains("    (scatter price_k mpg if foreign == 0, mcolor(navy)"));
    assert!(output.contains("local measures price_k mpg      weight"));
    assert!(output.contains("\n    name(predicted_price, replace)\n;\n#delimit cr"));
    let issues = lint(&output);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, Severity::Warning);
    assert_eq!(issues[0].code, "ST001");
    assert_eq!(&output[issues[0].offset..], "\"Unclosed sample string\n");
    check(source, &output);
}

#[test]
fn structural_errors_return_original_diagnostics_without_partial_output() {
    for broken in [
        "gen x=\"open",
        "/* open",
        "di (1",
        "di ]",
        "di (]",
        "if x {",
        "}",
        "program define foo",
        "di `oops",
        "di ${oops",
        "list ///",
        "#d ;\nlist x",
    ] {
        let source = format!("  di \"warning\n  gen  x=y+1\n{broken}");
        let FormatError::Syntax(diagnostics) = format(&source).unwrap_err() else {
            panic!("missing syntax diagnostics for {source:?}");
        };
        assert_eq!(diagnostics.len(), 2, "{source:?}");
        assert_eq!(diagnostics[0].severity, Severity::Warning);
        assert_eq!(diagnostics[1].severity, Severity::Error);
        for (actual, expected) in diagnostics.iter().zip(lint(&source)) {
            assert_eq!(actual.code, expected.code);
            assert_eq!(actual.offset, expected.offset);
        }
    }
}

#[test]
fn formats_short_commands_without_expanding_their_names() {
    for (source, expected) in [
        ("g y=runiform()", "g y = runiform()"),
        ("cap ge  y=x+1", "cap ge y = x + 1"),
        ("cou if x>2", "cou if x > 2"),
        ("as runiform()<1", "as runiform() < 1"),
        ("sca foo=runiform()", "sca foo = runiform()"),
        ("mat  M=(runiform())", "mat M=(runiform())"),
        ("ta x,missing", "ta x, missing"),
        ("cor x z,means", "cor x z, means"),
    ] {
        check(source, expected);
    }
}

#[test]
fn locally_defined_simul_preserves_the_literal_argument_string() {
    let source = r#"clear all
program define simul
    assert `"`0'"' == "value,  reps(2): display  1+2"
end
simul value,  reps(2): display  1+2
display "PASS"
"#;
    check(source, source);
    check(
        "prog def simul\nend\n#d ;\nqui simul value,  reps(2):\n  display  1+2   ; sum  x,detail;\n#d cr",
        "prog def simul\nend\n#d ;\nqui simul value,  reps(2):\n  display  1+2   ; sum x, detail;\n#d cr",
    );
    check(
        "program simul\nend\nsimulate,  reps(2): sum  x,detail\nsimul raw,  args: di  1+2",
        "program simul\nend\nsimulate, reps(2): sum x, detail\nsimul raw,  args: di  1+2",
    );
    check(
        "program define g\nend\nsimul,  reps(2) sa(file  name,replace): g  x=1+2",
        "program define g\nend\nsimul, reps(2) sa(file  name,replace): g  x=1+2",
    );
    check(
        "program rawargs, rclass\nend\nsimul check=r(ok),reps(2): rawargs a,  b: display  1+2",
        "program rawargs, rclass\nend\nsimul check=r(ok), reps(2): rawargs a,  b: display  1+2",
    );
}

#[test]
fn simulate_saving_preserves_literal_filenames_and_formats_the_inner_command() {
    check(
        "simul avg=r(mean),reps(2) sa(file  name.dta,replace): sum   x,detail",
        "simul avg=r(mean), reps(2) sa(file  name.dta,replace): sum x, detail",
    );
    for option in ["saving", "sa", "sav", "savi", "savin"] {
        for end in ["", ";"] {
            let begin = if end == ";" { "#delimit ;\n" } else { "" };
            let source = format!(
                "{begin}simulate avg=r(mean), reps(2) {option}(file  name.dta, replace): summarize   x{end}"
            );
            let expected = format!(
                "{begin}simulate avg=r(mean), reps(2) {option}(file  name.dta, replace): summarize x{end}"
            );
            check(&source, &expected);
        }
    }
    check(
        "simulate avg=r(mean), reps(2) saving(\"file  name.dta\", replace): summarize   x",
        "simulate avg=r(mean), reps(2) saving(\"file  name.dta\", replace): summarize x",
    );
}

#[test]
fn simulate_macro_defined_options_are_preserved_without_freezing_inner_command() {
    let mut options = stata_fmt::LintOptions::default();
    options.line_length = stata_fmt::LineLength::new(200).unwrap();
    for header in [
        "simul avg=r(mean),reps(2) `opt'(file  name.dta,replace):",
        "simulate avg=r(mean) `opts' saving(file  name.dta, replace):",
        "simulate avg=r(mean) `opts' sa(file  name.dta, replace):",
        "simulate avg=r(mean), reps(2) `opt'(file  name.dta, replace):",
        "simulate avg=r(mean), reps(2) ${opt}(file  name.dta, replace):",
        "simulate `macval(stats)', reps(2) saving(file  name.dta, replace):",
        "simulate avg=r(mean), reps(`c(k)') saving(file  name.dta, replace):",
    ] {
        for end in ["", ";"] {
            let begin = if end == ";" { "#delimit ;\n" } else { "" };
            let source = format!("{begin}{header} summarize   x,detail{end}");
            let expected = format!("{begin}{header} summarize x, detail{end}");
            let output = stata_fmt::format_with_options(&source, &options).unwrap();
            assert_eq!(output, expected);
            assert_eq!(
                stata_fmt::format_with_options(&output, &options).unwrap(),
                output
            );
        }
    }
}
