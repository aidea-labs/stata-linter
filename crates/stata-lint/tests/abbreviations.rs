use stata_lint::lint_with_style;

#[test]
fn short_spellings_keep_diagnostics_and_original_offsets() {
    // Compare positions relative to the arguments, including UTF-8 and prefixes.
    let findings = |name: &str, args: &str| {
        let head = format!("cap qui {name}");
        let source = format!("{head} {args}");
        lint_with_style(&source)
            .into_iter()
            .map(|f| (f.diagnostic.code, f.diagnostic.offset - head.len()))
            .collect::<Vec<_>>()
    };
    for (full, min, args, expected) in [
        ("generate", 1, "变量=runiform()", "ST017 ST017 ST021"),
        ("count", 3, "if x>2", "ST017 ST020 ST017"),
        ("assert", 2, "runiform()<1", "ST021 ST017 ST017"),
        ("scalar", 3, "foo=runiform()", "ST017 ST017 ST021"),
        ("matrix", 3, "M=(runiform())", "ST021"),
        ("tabulate", 2, "x,missing", "ST015"),
        ("correlate", 3, "x z,means", "ST015"),
    ] {
        let reference = findings(full, args);
        let codes: Vec<_> = reference.iter().map(|&(code, _)| code).collect();
        assert_eq!(codes.join(" "), expected, "{full}");
        for end in min..full.len() {
            let name = &full[..end];
            assert_eq!(findings(name, args), reference, "{name}");
        }
    }
}

#[test]
fn unrelated_names_and_local_programs_do_not_inherit_builtin_rules() {
    for source in [
        "co if x>2",
        "a runiform()<1",
        "t x,missing",
        "gena y=runiform()",
        "correlatex x z,means",
        "g`suffix' y=runiform()",
        "program define g\nend\ng y=runiform()",
        "program define cou\nend\ncou if x>2",
        "program define sca\nend\nsca foo=runiform()",
        "set seed 42\nge y = runiform()",
        "coun if x > 2 & x < .",
    ] {
        assert!(lint_with_style(source).is_empty(), "{source}");
    }
}

#[test]
fn local_programs_take_precedence_at_every_prefix_position() {
    for (program, call) in [
        ("simul", "simul value,  reps(2): display  1+2"),
        ("simul", "cap: qui simul value,  reps(2): noi count if x>2"),
        ("simul", "by id: simul x,  y: qui gen z=runiform()"),
        ("simul", "simulate, reps(2): simul value,  opt: di  x+y"),
        (
            "simul",
            "simul value,  opt: simulate,  reps(2): sum  x,detail",
        ),
        ("simul", "simul raw  text ///\n  x,y  "),
        ("simul", "simul raw,  value: `cmd'  x  "),
        ("simulate", "qui simulate raw,  text: display  1+2"),
        ("qui", "cap qui  simul value,  reps(2): count if x>2"),
        ("g", "simul, reps(2): qui g  x=runiform() if y>2"),
    ] {
        let source = format!("program define {program}\nend\n{call}");
        let findings = lint_with_style(&source);
        assert!(findings.is_empty(), "{source}: {findings:?}");
    }
}

#[test]
fn text_passed_to_a_local_program_cannot_define_a_macro() {
    let source = "program define simul\nend\nsimul x: local i 1\ndi `i'\nlocal i later";
    let findings = lint_with_style(source);
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].diagnostic.code, "ST022");
    assert_eq!(findings[0].diagnostic.offset, source.find("`i'").unwrap());
}

#[test]
fn standalone_plot_spellings_do_not_leak_into_subcommands_or_scalars() {
    for name in [
        "sca", "scat", "scatt", "scatte", "twow", "twowa", "gra", "grap",
    ] {
        let source = format!("{name}  x z,nodraw");
        assert!(lint_with_style(&source).is_empty(), "{source}");
    }
    for name in [
        "sc",
        "scatter",
        "tw sca",
        "two scatte",
        "gr twow scatt",
        "graph twowa scat",
    ] {
        let source = format!("{name}  x z,nodraw");
        let codes: Vec<_> = lint_with_style(&source)
            .into_iter()
            .map(|f| f.diagnostic.code)
            .collect();
        assert_eq!(codes, ["ST016", "ST015"], "{source}");
    }
}
