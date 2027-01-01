use stata_fmt::{IndentWidth, LineLength, LintOptions, WrapMode, format, format_with_options};
use stata_lint::lint_with_options;

fn settings(columns: usize) -> LintOptions {
    let mut options = LintOptions::default();
    options.line_length = LineLength::new(columns).unwrap();
    options
}

fn check(source: &str, expected: &str, options: &LintOptions) {
    let result = format_with_options(source, options).unwrap();
    assert_eq!(result, expected);
    assert_eq!(format_with_options(&result, options).unwrap(), result);
    assert!(
        lint_with_options(&result, options)
            .iter()
            .all(|f| f.edit.is_none())
    );
}

#[test]
fn default_wrap_reserves_four_columns_and_preserves_each_line_ending() {
    let head = "regress price mpg weight length headroom trunk turn displacement gear_ratio,";
    let command = format!("{head} vce(robust)");
    assert_eq!(head.len() + " ///".len(), 80);
    assert_eq!(
        format(&command).unwrap(),
        format!("{head} ///\n    vce(robust)")
    );
    for newline in ["\n", "\r\n", "\r"] {
        let expected = format!("{head} ///{newline}    vce(robust)");
        check(
            &format!("{command}{newline}{command}"),
            &format!("{expected}{newline}{expected}"),
            &LintOptions::default(),
        );
        check(
            &format!("{command}{newline}"),
            &format!("{expected}{newline}"),
            &LintOptions::default(),
        );
    }
    check(
        &command,
        "regress price mpg weight length headroom trunk turn displacement ///\n    gear_ratio, vce(robust)",
        &settings(79),
    );
    check(&command, &command, &settings(command.len()));
}

#[test]
fn wraps_standard_variable_lists_even_without_options() {
    for name in [
        "reg",
        "regr",
        "regress",
        "xtreg",
        "logit",
        "probit",
        "l",
        "li",
        "list",
        "su",
        "sum",
        "summ",
        "summarize",
        "keep",
        "drop",
        "sort",
        "order",
        "describe",
        "tabstat",
        "corr",
    ] {
        let source = format!("{name} price mpg displacement trunk");
        let expected = format!("{name} price mpg ///\n    displacement trunk");
        let mut options = settings(24);
        for mode in [WrapMode::Structural, WrapMode::Compact] {
            options.wrap = mode;
            check(&source, &expected, &options);
        }
        options.wrap = WrapMode::Report;
        check(&source, &source, &options);
        options.wrap = WrapMode::Structural;
        options.ignore("ST024").unwrap();
        check(&source, &source, &options);
    }
}

#[test]
fn packs_complete_variable_groups_and_options_on_aligned_continuations() {
    check(
        "reg y i.(a b) ## c.mpg L(1/3).x v1 - v9 `ctrl' ${x} end [pw = w * 2], vce(cluster id) level(95)",
        concat!(
            "reg y i.(a b) ## c.mpg ///\n",
            "    L(1/3).x v1 - v9 ///\n",
            "    `ctrl' ${x} end ///\n",
            "    [pw = w * 2], ///\n",
            "    vce(cluster id) level(95)"
        ),
        &settings(30),
    );
    check(
        "reg 价格 c.age##i.group L(1/3).x a1-a5 `controls' tail, vce(robust)",
        concat!(
            "reg 价格 ///\n",
            "    c.age##i.group ///\n",
            "    L(1/3).x a1-a5 ///\n",
            "    `controls' tail, ///\n",
            "    vce(robust)"
        ),
        &settings(24),
    );
    check(
        "ivregress 2sls y income controls (x = z w), vce(robust)",
        "ivregress 2sls y income ///\n    controls (x = z w), ///\n    vce(robust)",
        &settings(28),
    );
}

#[test]
fn keeps_prefixes_and_the_first_variable_on_the_initial_line() {
    let mut options = settings(32);
    options.indent_width = IndentWidth::new(2).unwrap();
    check(
        "if ok {\r\ncap by id,sort: qui reg y income exp sector age x y z a w v i.group,robust level(95)\r\n}",
        concat!(
            "if ok {\r\n",
            "  cap by id, sort: qui reg y ///\r\n",
            "    income exp sector age x ///\r\n",
            "    y z a w v i.group, ///\r\n",
            "    robust level(95)\r\n",
            "}"
        ),
        &options,
    );
    let source = "cap by id, sort: qui reg y income exp sector age";
    check(source, source, &settings(29));
}

#[test]
fn skips_unsafe_variable_lists() {
    for source in [
        "drop in 1/5 if (weight == 10 & mpg == 0)",
        "list price mpg displacement, `options'",
        "list price mpg displacement // note",
        "program sum\nend\nsum price mpg displacement",
        "sum`suffix' price mpg displacement",
        "listprice price mpg displacement",
        "// fmt: off\nlist price mpg displacement\n// fmt: on",
        "reg y c.a_very_long_name##i.group weight",
        "reg y price mpg displacement, vce(cluster long_variable_name)",
    ] {
        check(source, source, &settings(24));
    }
}

#[test]
fn manual_groups_keep_their_breaks_and_continuation_comments() {
    let source = concat!(
        "regress price mpg /// controls\r\n",
        "    weight length headroom trunk turn displacement gear_ratio foreign rep78, /// final options\n",
        "    vce(robust) level(95)"
    );
    let expected = concat!(
        "regress price mpg /// controls\r\n",
        "    weight length headroom trunk turn displacement ///\n",
        "    gear_ratio foreign rep78, /// final options\n",
        "    vce(robust) level(95)"
    );
    let mut options = settings(56);
    for mode in [WrapMode::Structural, WrapMode::Compact] {
        options.wrap = mode;
        check(source, expected, &options);
        assert!(lint_with_options(expected, &options).is_empty());
        assert_eq!(
            stata_fmt::fix_with_options(source, &options).unwrap(),
            source
        );
    }
    check(source, source, &settings(120));
    check(expected, expected, &settings(120));
    options.wrap = WrapMode::Report;
    check(source, source, &options);
    options.wrap = WrapMode::Structural;
    options.ignore("ST024").unwrap();
    check(source, source, &options);
}

#[test]
fn manual_lines_split_only_at_recognized_boundaries() {
    let mut options = settings(24);
    for mode in [WrapMode::Structural, WrapMode::Compact] {
        options.wrap = mode;
        check(
            "list price mpg ///\n    displacement trunk gear_ratio",
            "list price mpg ///\n    displacement ///\n    trunk gear_ratio",
            &options,
        );
        for head in ["reg y x if", "gen ok ="] {
            check(
                &format!("{head} a == 1 & ///\n    b == 2 & c == 3 & d == 4"),
                &format!("{head} a == 1 & ///\n    b == 2 & ///\n    c == 3 & d == 4"),
                &options,
            );
        }
        check(
            "reg y x, ///\n    robust beta level(95)",
            "reg y x, ///\n    robust beta ///\n    level(95)",
            &options,
        );
        check(
            "reg y x, robust beta /// keep this\n    level(95)",
            if mode == WrapMode::Structural {
                "reg y x, ///\n    robust ///\n    beta /// keep this\n    level(95)"
            } else {
                "reg y x, robust ///\n    beta /// keep this\n    level(95)"
            },
            &options,
        );
        check(
            "#d ;\nlist price mpg displacement\n;\n#d cr",
            "#d ;\nlist price mpg\n    displacement\n;\n#d cr",
            &options,
        );
        check(
            "#delimit ;\nmarginsplot, recast(line)\n    title(\"Keep this layout\")\n;\n#delimit cr",
            "#delimit ;\nmarginsplot,\n    recast(line)\n    title(\"Keep this layout\")\n;\n#delimit cr",
            &options,
        );
        let mut plot_options = settings(22);
        plot_options.wrap = mode;
        check(
            "tw (scatter y x) /// keep this\n    (line y x), legend(off)",
            "tw (scatter y x) /// keep this\n    (line y x), ///\n    legend(off)",
            &plot_options,
        );
    }
}

#[test]
fn manual_plot_layers_and_options_preserve_their_own_nesting_and_line_endings() {
    let source = concat!(
        "twoway /// 示例\r",
        "    (scatter price mpg, mcolor(navy) msymbol(Oh) msize(small)) /// controls\r\n",
        "    (line price mpg), ///\n",
        "    title(\"Price ///, x\") xtitle(\"Miles per gallon\") /// titles\r",
        "    legend(order(1 \"Price\" 2 \"Fit\") rows(1) position(6) region(lstyle(none)))"
    );
    let expected = concat!(
        "twoway /// 示例\r",
        "    (scatter price mpg, ///\r\n",
        "        mcolor(navy) msymbol(Oh) ///\r\n",
        "        msize(small)) /// controls\r\n",
        "    (line price mpg), ///\n",
        "    title(\"Price ///, x\") ///\r",
        "    xtitle(\"Miles per gallon\") /// titles\r",
        "    legend(order(1 \"Price\" 2 \"Fit\") ///\r",
        "        rows(1) position(6) region(lstyle(none)))"
    );
    check(source, expected, &settings(56));
    check(expected, expected, &settings(120));
    check(
        concat!(
            "twoway ///\n",
            "    (scatter price mpg, ///\n",
            "        mcolor(navy) msymbol(Oh) msize(small)) /// controls\n",
            "    (line price mpg)"
        ),
        concat!(
            "twoway ///\n",
            "    (scatter price mpg, ///\n",
            "        mcolor(navy) msymbol(Oh) ///\n",
            "        msize(small)) /// controls\n",
            "    (line price mpg)"
        ),
        &settings(44),
    );
}

#[test]
fn manual_semicolon_breaks_use_no_markers_and_only_move_a_long_lines_terminator() {
    let mut options = settings(36);
    options.indent_width = IndentWidth::new(2).unwrap();
    check(
        concat!(
            "#delimit ;\nif ok {;\n",
            "  marginsplot,\n",
            "    recast(line) title(\"Price; USD\") ytitle(\"Price\")\r\n",
            "    name(p, replace);\n",
            "  reg y x,\n",
            "    vce(cluster `id') level(95) noconstant;\n",
            "};\n#delimit cr"
        ),
        concat!(
            "#delimit ;\nif ok {;\n",
            "  marginsplot,\n",
            "    recast(line)\r\n",
            "    title(\"Price; USD\")\r\n",
            "    ytitle(\"Price\")\r\n",
            "    name(p, replace);\n",
            "  reg y x,\n",
            "    vce(cluster `id') level(95)\n",
            "    noconstant\n",
            "  ;\n",
            "};\n#delimit cr"
        ),
        &options,
    );
}

#[test]
fn manual_groups_protect_opaque_text_comments_and_unknown_options() {
    for source in [
        "list price ///\n    mpg weight displacement // keep",
        "reg y ///\n    price mpg weight /* notes */ displacement",
        "reg y ///\n    price mpg weight displacement, `options'",
        "reg y ///\n    price mpg weight displacement, title(`=1 + 2')",
        "reg y x, ///\n    title(\"too long to fit or split\")",
        "local text list y ///\n    price mpg weight displacement",
        "program define list\nend\nlist price ///\n    mpg weight displacement",
        "custom_command x ///\n    price mpg weight displacement",
        "// fmt: off\nlist price ///\n    mpg weight displacement\n// fmt: on",
        "#d ;\nlist price\n    mpg weight displacement; list y;\n#d cr",
    ] {
        check(source, source, &settings(24));
    }
}

#[test]
fn width_is_measured_after_enabled_whitespace_edits() {
    let source = "  reg   y   x   ,vce(robust)  ";
    check(source, "reg y x, vce(robust)", &settings(20));
    check(
        "reg y x,vce(robust)",
        "reg y x, ///\n    vce(robust)",
        &settings(19),
    );
    let mut options = settings(19);
    options.ignore("ST015").unwrap();
    check(source, "reg y x   , ///\n    vce(robust)", &options);
    check("reg y x,vce(robust)", "reg y x,vce(robust)", &options);
}

#[test]
fn mixed_newlines_and_protected_lines_keep_their_own_boundaries() {
    let command = "reg y x, robust beta level(95)";
    let protected = format!("// fmt: off\r\n{command}\r\n// fmt: on\n{command} // keep\r");
    let source = format!("{command}\n{protected}{command}\r\n{command}\r");
    let expected = format!(
        "reg y x, ///\n    robust beta level(95)\n{protected}\
         reg y x, ///\r\n    robust beta level(95)\r\n\
         reg y x, ///\r    robust beta level(95)\r"
    );
    check(&source, &expected, &settings(26));
}

#[test]
fn modes_group_intact_options_and_respect_ignored_width() {
    let source = "reg y x, robust beta level(95) noconstant coeflegend";
    let mut options = settings(29);
    check(
        source,
        "reg y x, ///\n    robust beta level(95) ///\n    noconstant coeflegend",
        &options,
    );
    options.wrap = WrapMode::Compact;
    check(
        source,
        "reg y x, robust beta ///\n    level(95) noconstant ///\n    coeflegend",
        &options,
    );
    options.wrap = WrapMode::Report;
    check(source, source, &options);
    assert_eq!(
        lint_with_options(source, &options)[0].diagnostic.code,
        "ST024"
    );
    options.wrap = WrapMode::Structural;
    options.ignore("ST024").unwrap();
    check(source, source, &options);
    assert!(lint_with_options(source, &options).is_empty());
}

#[test]
fn prefixed_commands_in_programs_and_loops_wrap_after_the_outer_comma() {
    let mut options = settings(56);
    options.indent_width = IndentWidth::new(2).unwrap();
    check(
        concat!(
            "program p\nforeach v of varlist a b {\n",
            "cap by id,sort: qui reg 价 x if inlist(x,1,2),vce(cluster id) level(95) noconstant\n",
            "}\nend"
        ),
        concat!(
            "program p\n  foreach v of varlist a b {\n",
            "    cap by id, sort: qui reg 价 x if inlist(x, 1, 2), ///\n",
            "      vce(cluster id) level(95) noconstant\n",
            "  }\nend"
        ),
        &options,
    );
}

#[test]
fn structural_and_compact_modes_choose_different_filter_boundaries() {
    let source = concat!(
        "regress price c.mpg##i.foreign weight length ",
        "if mpg > 15 & weight < 4500 & !missing(rep78), vce(robust) level(95)"
    );
    let mut options = LintOptions::default();
    check(
        source,
        concat!(
            "regress price c.mpg##i.foreign weight length ///\n",
            "    if mpg > 15 & weight < 4500 & !missing(rep78), ///\n",
            "    vce(robust) level(95)"
        ),
        &options,
    );
    options.wrap = WrapMode::Compact;
    check(
        source,
        concat!(
            "regress price c.mpg##i.foreign weight length if mpg > 15 & weight < 4500 & ///\n",
            "    !missing(rep78), vce(robust) level(95)"
        ),
        &options,
    );
    options.wrap = WrapMode::Report;
    check(source, source, &options);
    options.wrap = WrapMode::Structural;
    options.ignore("ST024").unwrap();
    check(source, source, &options);
}

#[test]
fn structural_groups_depend_on_the_comma_and_marker_fitting_together() {
    let head = "reg y x if a == 1 & b == 2,";
    let command = format!("{head} robust");
    let columns = head.len() + " ///".len();
    check(
        &command,
        &format!("{head} ///\n    robust"),
        &settings(columns),
    );
    check(
        &command,
        "reg y x ///\n    if a == 1 & b == 2, ///\n    robust",
        &settings(columns - 1),
    );
    check(
        "reg price mpg displacement trunk if ok, robust",
        "reg price mpg ///\n    displacement trunk ///\n    if ok, ///\n    robust",
        &settings(28),
    );
}

#[test]
fn filters_break_only_after_outer_logical_operators() {
    check(
        concat!(
            "list price if (a & b) | cond(x & y, 1, 0) & ",
            "v[ok | yes] == 2 | region == \"North & South\""
        ),
        concat!(
            "list price ///\n",
            "    if (a & b) | cond(x & y, 1, 0) & ///\n",
            "    v[ok | yes] == 2 | ///\n",
            "    region == \"North & South\""
        ),
        &settings(40),
    );
    for source in [
        "reg y x if (a == 1 & b == 2 & c == 3), robust",
        "reg y x if cond(a & b, 1, 0) == 1, robust",
        "reg y x if a == 1 & b == 2, `options'",
        "list x if a == 1 & b == 2 in 1/",
        "list x if a == 1 & b == 2 [unknown=w]",
        "keep if a == 1 & b == 2 &",
        "keep if a == 1 & b == 2 & c == 3 // keep",
        "reg y x if a == 1 & b == 2 // note",
        "#delimit ;\nlist x if a == 1 & b == 2; list y;\n#delimit cr",
    ] {
        check(source, source, &settings(24));
    }
}

#[test]
fn wrapping_stops_at_a_program_even_when_its_name_looks_like_a_prefix() {
    let tail = "sum price mpg displacement weight length turn trunk gear_ratio";
    let mut options = settings(48);
    for mode in [WrapMode::Compact, WrapMode::Structural] {
        options.wrap = mode;
        let builtin = format!("simul, reps(2): {tail}");
        let wrapped = format_with_options(&builtin, &options).unwrap();
        assert!(wrapped.contains("///"), "{wrapped}");
        for call in [
            builtin,
            format!("qui simul, reps(2): {tail}"),
            format!("simulate, reps(2): simul, reps(2): {tail}"),
            format!("simul x: qui /// keep\n    {tail}"),
            format!("#d ;\nsimul, reps(2): {tail};\n#d cr"),
            "simul value: tw sc x z, title(\"First title\") legend(off) name(p, replace)".into(),
        ] {
            let source = format!("program define simul\nend\n{call}");
            check(&source, &source, &options);
        }
    }
}

#[test]
fn abbreviated_logical_commands_wrap_unless_shadowed_by_local_programs() {
    for head in ["g ok =", "ge ok =", "as", "asser"] {
        let source = format!("{head} left == 1 & right == 2");
        let expected = format!("{head} left == 1 & ///\n    right == 2");
        check(&source, &expected, &settings(23));
        let name = head.split_whitespace().next().unwrap();
        let local = format!("program define {name}\nend\n{source}");
        check(&local, &local, &settings(23));
    }
}

#[test]
fn logical_assignments_keep_operators_and_unary_signs_with_their_operands() {
    let source = concat!(
        "generate byte eligible = !missing(mpg, weight, rep78) & mpg >= 20 & ",
        "weight <= 4000 & rep78 >= 3 & price < 10000"
    );
    let expected = concat!(
        "generate byte eligible = !missing(mpg, weight, rep78) & mpg >= 20 & ///\n",
        "    weight <= 4000 & rep78 >= 3 & price < 10000"
    );
    let mut options = LintOptions::default();
    check(source, expected, &options);
    options.wrap = WrapMode::Compact;
    check(source, expected, &options);
    options.wrap = WrapMode::Report;
    check(source, source, &options);
    options.wrap = WrapMode::Structural;
    options.ignore("ST024").unwrap();
    check(source, source, &options);
    check(
        "gen byte ok=-mpg<-2&rep78>=3|!missing(price)",
        "gen byte ok = -mpg < -2 & ///\n    rep78 >= 3 | ///\n    !missing(price)",
        &settings(29),
    );
    check(
        "by id: qui replace flag = a & b | c",
        "by id: qui replace flag = a & ///\n    b | c",
        &settings(33),
    );
}

#[test]
fn assignment_filters_respect_structural_and_compact_modes() {
    check(
        "gen y = x if a == 1 & b == 2",
        "gen y = x ///\n    if a == 1 & b == 2",
        &settings(24),
    );
    let source = "replace eligible = 1 if mpg > 15 & weight <= 4500 & !missing(rep78) in 1/50";
    let mut options = settings(38);
    check(
        source,
        "replace eligible = 1 ///\n    if mpg > 15 & weight <= 4500 & ///\n    !missing(rep78) in 1/50",
        &options,
    );
    options.wrap = WrapMode::Compact;
    check(
        source,
        "replace eligible = 1 if mpg > 15 & ///\n    weight <= 4500 & ///\n    !missing(rep78) in 1/50",
        &options,
    );
}

#[test]
fn assertions_and_block_headers_preserve_nested_and_quoted_operators() {
    check(
        "assert (a & b) | cond(x & y, -1, 0) & v[ok | yes] == 2 | region == \"North & South\"",
        concat!(
            "assert (a & b) | cond(x & y, -1, 0) & ///\n",
            "    v[ok | yes] == 2 | ///\n",
            "    region == \"North & South\""
        ),
        &settings(41),
    );
    let mut options = settings(28);
    options.indent_width = IndentWidth::new(2).unwrap();
    for keyword in ["if", "while", "else if"] {
        let source =
            format!("program p\r\n{keyword} -x<-2|`value'>0&mpg<=${{cutoff}} {{\r\n}}\r\nend");
        let expected = format!(
            "program p\r\n  {keyword} -x < -2 | ///\r\n    `value' > 0 & ///\r\n    mpg <= ${{cutoff}} {{\r\n  }}\r\nend"
        );
        check(&source, &expected, &options);
    }
}

#[test]
fn skips_ambiguous_protected_and_unbreakable_logical_commands() {
    for source in [
        "gen ok = cond(a > 0 & b > 0, 1, 0)",
        "replace ok = (a & b) if verified == 1",
        "gen ok = a + b - c + d - e",
        "assert a == 1 & b == 2 &",
        "assert a == 1 | | b == 2 & c == 3",
        "assert `=a == 1 & b == 2' | c == 3",
        "assert a == 1 & (b == 2 & c == 3 & d == 4)",
        "if a == 1 & b == 2 display 1",
        "local expr a == 1 & b == 2",
        "global expr a == 1 & b == 2",
        "program define assert\nend\nassert a == 1 & b == 2 & c == 3",
        "gen ok = a == 1 & b == 2 // note",
        "// fmt: off\nassert a == 1 & b == 2 & c == 3\n// fmt: on",
        "#delimit ;\nassert a == 1 & b == 2 & c == 3; // keep\n#delimit cr",
    ] {
        check(source, source, &settings(24));
    }
}

#[test]
fn commands_without_a_varlist_keep_their_first_qualifier() {
    check(
        "drop in 1/5 if weight == 10",
        "drop in 1/5 ///\n    if weight == 10",
        &settings(24),
    );
    check(
        "keep if a == b & price > 0",
        "keep if a == b & ///\n    price > 0",
        &settings(24),
    );
    for name in ["keep", "drop", "list", "qui sum"] {
        let condition = "if income > 0 & !missing(income) & age >= 18 & age <= 65 & !missing(age)";
        check(
            &format!("{name} {condition}"),
            &format!(
                "{name} if income > 0 & !missing(income) & ///\n    age >= 18 & age <= 65 & !missing(age)"
            ),
            &settings(52),
        );
    }
}

#[test]
fn ranges_and_weights_stay_whole_and_in_source_order() {
    check(
        "reg price mpg if inlist(id, 1, 2) & !missing(age) in 1/50 [aw=w], robust",
        concat!(
            "reg price mpg ///\n",
            "    if inlist(id, 1, 2) & ///\n",
            "    !missing(age) in 1/50 ///\n",
            "    [aw=w], ///\n",
            "    robust"
        ),
        &settings(29),
    );
    check(
        "sum price mpg [pw=`w'] in 1/${last} if x == `ok'",
        "sum price mpg ///\n    [pw=`w'] in 1/${last} ///\n    if x == `ok'",
        &settings(30),
    );
    check(
        "list price displacement in 1/50",
        "list price displacement ///\n    in 1/50",
        &settings(27),
    );
    check(
        "sum price displacement [aw=w]",
        "sum price displacement ///\n    [aw=w]",
        &settings(26),
    );
}

#[test]
fn loop_interactions_and_macros_stay_intact_when_the_options_wrap() {
    let head = "quietly regress price c.`v'##i.foreign weight displacement gear_ratio,";
    let tail = "vce(robust) level(95)";
    let source = format!("foreach v in mpg length {{\n{head} {tail}\n}}");
    for width in [2, 4] {
        let pad = " ".repeat(width);
        let options = LintOptions::new(IndentWidth::new(width).unwrap());
        check(
            &source,
            &format!("foreach v in mpg length {{\n{pad}{head} ///\n{pad}{pad}{tail}\n}}"),
            &options,
        );
    }
    check(
        "reg y $x, vce(cluster `id') level(95)",
        "reg y $x, ///\n    vce(cluster `id') level(95)",
        &settings(34),
    );
}

#[test]
fn nested_commas_quoted_text_and_option_arguments_remain_intact() {
    for name in [
        "reg",
        "regre",
        "regress",
        "ivregress",
        "xtreg",
        "logit",
        "probit",
    ] {
        let head = format!(r#"{name} y x if inlist(x, "中文,变量", "b"),"#);
        let tail = r#"vce(bootstrap, reps(30) seed(1))"#;
        check(
            &format!("{head} {tail}"),
            &format!("{head} ///\n    {tail}"),
            &settings(46),
        );
    }
    let tail = r#"title("x,  y // z") level(95)"#;
    check(
        &format!("reg y x, {tail}"),
        &format!("reg y x, ///\n    {tail}"),
        &settings(34),
    );
}

#[test]
fn skips_protected_ambiguous_and_unbreakable_commands() {
    for source in [
        "// fmt: off\nreg y x, robust beta level(95)\n// fmt: on",
        "reg y x, robust beta level(95) // comment",
        "reg y x, robust beta level(95) /* end */",
        "reg y /* skip */ x, robust beta level(95)",
        "reg`suffix' y x, robust beta level(95)",
        "`cmd' y x, robust beta level(95)",
        "reg y x, robust $options level(95)",
        "reg y x, robust `options' level(95)",
        "reg y x, robust beta, level(95)",
        "reg y x, robust beta level(95) = 2",
        "/// manual\nreg y x, robust beta level(95)",
        "reg y x, vce(cluster long_variable_name)",
        "reg y a_very_long_main_command, robust",
        "reghdfe y x, robust beta level(95)",
        "program define reg\nend\nreg y x, robust beta level(95)",
        "#delimit ;\nlist y; reg y x, robust beta level(95);\n#delimit cr",
        "local text reg y x, robust beta level(95)",
        "input str40 data\nreg y x, robust beta level(95)\nend",
    ] {
        for mode in [WrapMode::Structural, WrapMode::Compact] {
            let mut options = settings(24);
            options.wrap = mode;
            check(source, source, &options);
        }
    }
}

#[test]
fn plot_wrapping_respects_command_and_subcommand_spellings() {
    for head in [
        "sc",
        "scatter",
        "tw sc",
        "tw sca",
        "tw scat",
        "tw scatt",
        "tw scatte",
        "tw scatter",
        "two sc",
        "twoway sc",
        "gr tw sc",
        "graph two sc",
        "graph twow sc",
        "graph twowa sc",
        "graph twoway sc",
    ] {
        check(
            &format!("{head}  x z,title(\"Price per mile\")"),
            &format!("{head} x z, ///\n    title(\"Price per mile\")"),
            &settings(29),
        );
    }
    for head in [
        "sca",
        "scat",
        "scatt",
        "scatte",
        "twow sc",
        "twowa sc",
        "gra tw sc",
        "grap tw sc",
    ] {
        let source = format!("{head}  x z,title(\"Price per mile\")");
        check(&source, &source, &settings(29));
    }
    check(
        "gr twowa (sca x z if x==1,mcolor(red))",
        "gr twowa (sca x z if x == 1, ///\n        mcolor(red))",
        &settings(34),
    );
}

#[test]
fn single_plots_keep_the_command_and_variables_together_and_options_intact() {
    for head in [
        "scatter y x",
        "line y x",
        "marginsplot",
        "twoway (scatter y x)",
        "twoway scatter y x",
        "qui gr tw sc y x",
    ] {
        let source = format!(
            r#"{head}, title("A,  B || C") legend(order(1 "A, B") rows(1)) name(p, replace)"#
        );
        let structural = format!(
            r#"{head}, ///
    title("A,  B || C") ///
    legend(order(1 "A, B") rows(1)) ///
    name(p, replace)"#
        );
        let mut options = settings(46);
        check(&source, &structural, &options);
        assert!(lint_with_options(&structural, &options).is_empty());
        assert_eq!(
            stata_fmt::fix_with_options(&source, &options).unwrap(),
            source
        );
        options.wrap = WrapMode::Compact;
        let compact = format!(
            r#"{head}, title("A,  B || C") ///
    legend(order(1 "A, B") rows(1)) ///
    name(p, replace)"#
        );
        check(&source, &compact, &options);
        options.wrap = WrapMode::Report;
        check(&source, &source, &options);
        options.wrap = WrapMode::Structural;
        options.ignore("ST024").unwrap();
        check(&source, &source, &options);
    }
    let source = r#"twoway scatter y x, title("price, mpg")"#;
    check(
        source,
        "twoway scatter y x, ///\n    title(\"price, mpg\")",
        &settings(24),
    );
    check(source, source, &settings(22));
}

#[test]
fn single_plot_options_follow_layer_depth_and_delimiters() {
    let mut options = settings(48);
    options.indent_width = IndentWidth::new(2).unwrap();
    let source = concat!(
        "if ok {\r\n",
        "qui tw (scatter y x if inlist(g,1,2),mcolor(red) msymbol(Oh)),title(\"中,  文\") name(p,replace)\r\n",
        "}\r\n",
        "#d ;\n",
        "line y x if inlist(g,1,2), sort lcolor(blue) title(\"A; B\");\n",
        "#d cr\n",
        "marginsplot, recast(line) title(\"A; B\") name(g,replace)"
    );
    let expected = concat!(
        "if ok {\r\n",
        "  qui tw (scatter y x if inlist(g, 1, 2), ///\r\n",
        "      mcolor(red) ///\r\n",
        "      msymbol(Oh)), ///\r\n",
        "    title(\"中,  文\") ///\r\n",
        "    name(p, replace)\r\n",
        "}\r\n",
        "#d ;\n",
        "line y x if inlist(g, 1, 2),\n",
        "  sort\n",
        "  lcolor(blue)\n",
        "  title(\"A; B\")\n",
        ";\n",
        "#d cr\n",
        "marginsplot, ///\n",
        "  recast(line) ///\n",
        "  title(\"A; B\") ///\n",
        "  name(g, replace)"
    );
    check(source, expected, &options);
    assert!(lint_with_options(expected, &options).is_empty());
}

#[test]
fn single_plots_only_add_breaks_to_long_manual_lines() {
    let source = concat!(
        "tw (scatter y x, /// keep\n",
        "        mcolor(red) msymbol(Oh) msize(small)), ///\n",
        "    title(\"x\") name(p, replace)"
    );
    let expected = concat!(
        "tw (scatter y x, /// keep\n",
        "        mcolor(red) ///\n",
        "        msymbol(Oh) ///\n",
        "        msize(small)), ///\n",
        "    title(\"x\") name(p, replace)"
    );
    let mut options = settings(32);
    check(source, expected, &options);
    assert_eq!(
        stata_fmt::fix_with_options(source, &options).unwrap(),
        source
    );
    options.wrap = WrapMode::Report;
    let flat = source.replace("        mcolor", "    mcolor");
    check(&flat, &flat, &options);
}

#[test]
fn single_plots_skip_uncertain_or_indivisible_commands() {
    for source in [
        "tw scatter y x || line y x, title(\"A\") name(p, replace)",
        "scatter y x || line y x, title(\"A\") name(p, replace)",
        "tw (scatter y x || line y x), title(\"A\") name(p, replace)",
        "tw (scatter y x, `options'), title(\"A\") name(p, replace)",
        "tw scatter y x, title(\"A\") $options name(p, replace)",
        "tw scatter y x, title(\"A\"), name(p, replace)",
        "tw `plot' y x, title(\"A\") name(p, replace)",
        "line y x, title(\"A\") /* comment */ name(p, replace)",
        "scatter y x, title(\"A\") name(p, replace) // end",
        "marginsplot, title(\"Too long to break even on its own\")",
        "scatter y x, legend(order(1 \"A\") rows(1) position(6))",
        "program define line\nend\nline y x, title(\"A\") name(p, replace)",
        "// fmt: off\nscatter y x, title(\"A\") name(p, replace)\n// fmt: on",
        "#d ;\nline y x, title(\"A\") name(p, replace); list x;\n#d cr",
    ] {
        for mode in [WrapMode::Structural, WrapMode::Compact] {
            let mut options = settings(36);
            options.wrap = mode;
            check(source, source, &options);
        }
    }
}

#[test]
fn twoway_layers_and_legend_wrap_at_complete_options() {
    let source = concat!(
        "twoway (scatter price mpg if foreign == 0, mcolor(navy) msymbol(Oh) msize(small)) ",
        "(scatter price mpg if foreign == 1, mcolor(maroon) msymbol(Th) msize(small)) ",
        "(lfit price mpg, lcolor(black) lpattern(dash)), ",
        r#"title("Price and fuel economy") xtitle("Miles per gallon") "#,
        r#"legend(order(1 "Domestic" 2 "Foreign" 3 "Fit") rows(1) position(6) region(lstyle(none)))"#,
    );
    let mut options = LintOptions::default();
    let structural = r#"twoway ///
    (scatter price mpg if foreign == 0, ///
        mcolor(navy) msymbol(Oh) msize(small)) ///
    (scatter price mpg if foreign == 1, ///
        mcolor(maroon) msymbol(Th) msize(small)) ///
    (lfit price mpg, lcolor(black) lpattern(dash)), ///
    title("Price and fuel economy") ///
    xtitle("Miles per gallon") ///
    legend(order(1 "Domestic" 2 "Foreign" 3 "Fit") ///
        rows(1) position(6) region(lstyle(none)))"#;
    check(source, structural, &options);
    assert!(lint_with_options(structural, &options).is_empty());
    assert_eq!(
        stata_fmt::fix_with_options(source, &options).unwrap(),
        source
    );

    options.wrap = WrapMode::Compact;
    let compact = r#"twoway (scatter price mpg if foreign == 0, mcolor(navy) msymbol(Oh) ///
    msize(small)) (scatter price mpg if foreign == 1, mcolor(maroon) ///
    msymbol(Th) msize(small)) (lfit price mpg, lcolor(black) ///
    lpattern(dash)), title("Price and fuel economy") ///
    xtitle("Miles per gallon") ///
    legend(order(1 "Domestic" 2 "Foreign" 3 "Fit") rows(1) position(6) ///
    region(lstyle(none)))"#;
    check(source, compact, &options);
    assert!(lint_with_options(compact, &options).is_empty());

    options.wrap = WrapMode::Report;
    check(source, source, &options);
    options.wrap = WrapMode::Structural;
    options.ignore("ST024").unwrap();
    check(source, source, &options);
}

#[test]
fn twoway_preserves_prefixes_block_depth_nested_commas_and_text() {
    let mut options = settings(46);
    options.indent_width = IndentWidth::new(2).unwrap();
    for name in ["tw", "graph twoway", "gr tw"] {
        let source = format!(
            r#"if ok {{
qui {name} (scatter y x if inlist(g,1,2),mcolor(red) msymbol(Oh)) (line y x),title("a ) ,  // b") note(`"中文, "()" "') name(p,replace)
}}"#
        );
        let expected = format!(
            r#"if ok {{
  qui {name} ///
    (scatter y x if inlist(g, 1, 2), ///
      mcolor(red) msymbol(Oh)) ///
    (line y x), ///
    title("a ) ,  // b") ///
    note(`"中文, "()" "') ///
    name(p, replace)
}}"#
        );
        for newline in ["\n", "\r", "\r\n"] {
            check(
                &source.replace('\n', newline),
                &expected.replace('\n', newline),
                &options,
            );
        }
    }
}

#[test]
fn twoway_reserves_space_for_the_marker_only_on_nonfinal_lines() {
    let source = "tw (scatter y x, msymbol(Oh)) (line longer_variable_name x)";
    let first = "    (scatter y x, msymbol(Oh)) ///";
    check(
        source,
        &format!("tw ///\n{first}\n    (line longer_variable_name x)"),
        &settings(first.len()),
    );
    check(
        source,
        "tw ///\n    (scatter y x, ///\n        msymbol(Oh)) ///\n    (line longer_variable_name x)",
        &settings(first.len() - 1),
    );
    check(source, source, &settings(source.len()));
}

#[test]
fn twoway_leaves_ambiguous_locked_and_indivisible_plots_alone() {
    for source in [
        "// fmt: off\ntw (scatter y x) (line y x), legend(off)\n// fmt: on",
        "tw (scatter y x) (line y x) // note",
        "tw (scatter y x) /* comment */ (line y x)",
        "tw (scatter y x) (line y x), `options'",
        "tw (scatter y x, `options') (line y x)",
        "tw (scatter y x) (line y x), legend(order(1 \"Long text\" 2 \"Fit\") rows(1))",
        "tw (scatter y x) (line y x), title(\"Do not split my text\")",
        "tw (scatter y x) (line y x), title(\"a\"), legend(off)",
        "tw scatter y x || line y x, title(\"Graphs\")",
        "graph combine (scatter y x) (line y x)",
        "program define tw\nend\ntw (scatter y x) (line y x)",
        "local g tw (scatter y x) (line y x)",
        "input str40 data\ntw (scatter y x) (line y x)\nend",
    ] {
        for mode in [WrapMode::Structural, WrapMode::Compact] {
            let mut options = settings(22);
            options.wrap = mode;
            check(source, source, &options);
        }
    }
}

#[test]
fn semicolon_marginsplot_breaks_only_between_complete_options() {
    let source = r#"#delimit ;
marginsplot, recast(line) title("Predicted price by origin") ytitle("Price in USD") name(predicted_price, replace);
#delimit cr"#;
    let mut options = LintOptions::default();
    let expected = r#"#delimit ;
marginsplot,
    recast(line)
    title("Predicted price by origin")
    ytitle("Price in USD")
    name(predicted_price, replace)
;
#delimit cr"#;
    check(source, expected, &options);
    assert!(lint_with_options(expected, &options).is_empty());
    assert_eq!(
        stata_fmt::fix_with_options(source, &options).unwrap(),
        source
    );

    options.wrap = WrapMode::Compact;
    check(
        source,
        r#"#delimit ;
marginsplot, recast(line) title("Predicted price by origin")
    ytitle("Price in USD") name(predicted_price, replace)
;
#delimit cr"#,
        &options,
    );
    options.wrap = WrapMode::Report;
    check(source, source, &options);
    assert_eq!(
        lint_with_options(source, &options)[0].diagnostic.code,
        "ST024"
    );
    options.wrap = WrapMode::Structural;
    options.ignore("ST024").unwrap();
    check(source, source, &options);
}

#[test]
fn semicolon_commands_use_the_full_width_and_reset_on_delimit_cr() {
    let source = "#d ;\nlist price mpg displacement;";
    check(source, source, &settings(28));
    check(
        source,
        "#d ;\nlist price mpg displacement\n;",
        &settings(27),
    );
    check(
        concat!(
            "#d ;\r\n",
            "list price mpg displacement;\r",
            "list x if a == 1 & b == 2;\n",
            "assert a == 1 & b == 2 & c == 3;\r\n",
            "reg y x, robust beta level(95)  ;\n",
            "#delimit cr;\n",
            "reg y x, robust beta level(95)"
        ),
        concat!(
            "#d ;\r\n",
            "list price mpg\r    displacement\r;\r",
            "list x\n    if a == 1 & b == 2\n;\n",
            "assert a == 1 & b == 2 &\r\n    c == 3\r\n;\r\n",
            "reg y x,\n    robust beta\n    level(95)\n;\n",
            "#delimit cr;\n",
            "reg y x, ///\n    robust beta ///\n    level(95)"
        ),
        &settings(24),
    );
    check(
        "#d ;\r\ntw (scatter y x, msymbol(Oh)) (line y x), title(\"a;b\");",
        "#d ;\r\ntw\r\n    (scatter y x, msymbol(Oh))\r\n    (line y x),\r\n    title(\"a;b\")\r\n;",
        &settings(30),
    );
}

#[test]
fn semicolon_aligns_with_the_command_and_preserves_quoted_semicolons() {
    let mut options = settings(26);
    options.indent_width = IndentWidth::new(2).unwrap();
    let source = r#"#delimit ;
if ok {;
qui marginsplot,recast(line) title("Price; A // B") name(price,replace);
};"#;
    let expected = r#"#delimit ;
if ok {;
  qui marginsplot,
    recast(line)
    title("Price; A // B")
    name(price, replace)
  ;
};"#;
    for newline in ["\n", "\r\n", "\r"] {
        check(
            &source.replace('\n', newline),
            &expected.replace('\n', newline),
            &options,
        );
    }
}

#[test]
fn skips_protected_ambiguous_and_unbreakable_semicolon_commands() {
    for command in [
        "marginsplot, title(\"Too long to fit on its own\") name(p, replace);",
        "marginsplot, recast(line) $options;",
        "marginsplot, recast(line) /* keep */ name(p, replace);",
        "marginsplot, recast(line) name(p, replace); list y;",
        "list y; marginsplot, recast(line) name(p, replace);",
        "marginsplot, recast(line) title(\"abc;\ndef\");",
        "reg y x, title(\"abc;\ndef\") beta level(95);",
        "program define marginsplot;\nend;\nmarginsplot, recast(line) name(p, replace);",
        "// fmt: off\nmarginsplot, recast(line) name(p, replace);\n// fmt: on",
    ] {
        let source = format!("#delimit ;\n{command}\n#delimit cr");
        for mode in [WrapMode::Structural, WrapMode::Compact] {
            let mut options = settings(24);
            options.wrap = mode;
            check(&source, &source, &options);
        }
    }
    let stray = "reg y x, robust beta level(95);";
    check(stray, stray, &settings(24));
}

#[test]
fn simulation_prefix_keeps_statistic_specification_and_inner_command() {
    let source = "simulate (stats: avg=(r(mean))),reps(2): summarize mpg,detail";
    check(
        source,
        "simulate (stats: avg=(r(mean))), reps(2): summarize mpg, detail",
        &settings(80),
    );
}
