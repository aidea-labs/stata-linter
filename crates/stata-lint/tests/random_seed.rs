use stata_lint::{Severity, lint, lint_with_style};

fn warnings(source: &str) -> Vec<usize> {
    lint_with_style(source)
        .into_iter()
        .filter(|f| f.diagnostic.code == "ST021")
        .map(|f| {
            assert_eq!(f.diagnostic.severity, Severity::Warning);
            assert!(f.diagnostic.message.contains("set seed"));
            assert!(f.diagnostic.message.contains("reproduc"));
            assert!(f.edit.is_none());
            f.diagnostic.offset
        })
        .collect()
}

#[test]
fn locates_each_unseeded_operation_at_its_original_byte_offset() {
    for (source, target) in [
        ("sample 10, count", "sample"),
        ("quietly bysort 组: sample 25 if ok", "sample"),
        ("bsample", "bsample"),
        ("cap noi bsample 20, strata(group)", "bsample"),
        ("gen double 随机 = runiform()", "runiform"),
        ("generate x = ceil(10 * runiform(1, 5))", "runiform"),
        ("replace x = ///\r\n    rnormal(0, 1) if ok", "rnormal"),
        ("scalar u = runiform /* comment */ ()", "runiform"),
        ("local z = rnormal()", "rnormal"),
        ("glo z = rnormal(3)", "rnormal"),
        ("di sqrt(runiform())", "runiform"),
        ("keep if runiform() < .25", "runiform"),
        ("if runiform() < .5 {\n    count\n}", "runiform"),
    ] {
        assert_eq!(warnings(source), [source.find(target).unwrap()], "{source}");
        assert!(lint(source).is_empty(), "{source}");
    }
}

#[test]
fn respects_logical_command_order_in_both_delimiter_modes() {
    for source in [
        "gen 变量 = runiform() + rnormal()\nsample 20\nqui set ///\n    seed 42\nbsample\ngen x = runiform()",
        "#delimit ;\r\ngen 变量 = runiform() +\r\n    rnormal(); sample 20; set seed 42; bsample;\r\n#delimit cr\r\ngen x = runiform()",
    ] {
        assert_eq!(
            warnings(source),
            ["runiform", "rnormal", "sample"].map(|word| source.find(word).unwrap()),
            "{source}"
        );
    }
}

#[test]
fn recognizes_explicit_seeds_and_state_restoration() {
    for seed in [
        "set seed 0",
        "set seed 2147483647",
        "cap qui: set /* comment */ seed 123 // seed",
        "local n 123\nset seed `n'",
        "set seed ${seed}",
        "set rngstate `saved'",
    ] {
        let source =
            format!("{seed}\nsample 5\nbsample\ngen x = rnormal()\nreplace y = runiform()");
        assert!(warnings(&source).is_empty(), "{source}");
    }
}

#[test]
fn unrelated_text_and_incomplete_settings_do_not_seed_subsequent_commands() {
    for prefix in [
        "* set seed 1\n// set seed 2\n/* set seed 3 */",
        "di \"set seed 42\"",
        "local example set seed 42",
        "set sortseed 42",
        "set seed",
        "set seed -1",
        "set seed 2147483648",
        "set seed 1.5",
        "set seed 42 extra",
        "program define p\n    set seed 42\nend",
        "if ok {\n    set seed 42\n    bsample\n}",
        "input str15 s\nset seed 42\nend",
        "python:\nset seed 42\nend",
        "mata:\nset seed 42\nend",
    ] {
        let source = format!("{prefix}\nsample 5");
        assert_eq!(warnings(&source), [prefix.len() + 1], "{source}");
    }
}

#[test]
fn skips_text_options_unresolved_names_and_opaque_regions() {
    for source in [
        "di \"sample 10 and runiform()\"",
        "di `\"bsample and rnormal()\"'",
        "gen str20 s = \"runiform()\"",
        "local text runiform()",
        "global text gen x = rnormal()",
        "return local msg keep if runiform()",
        "label variable x keep if rnormal()",
        "notes: sample 10",
        "scatter y x, title(runiform())",
        "gen x = 1, rnormal(0,1)",
        "gen runiform = rnormal",
        "gen u = myruniform() + rnormal2()",
        "gen u = `prefix'runiform()",
        "gen u = runiform`suffix'()",
        "gen u = runiform(",
        "sample`cmd' 10",
        "list sample bsample",
        "version 18: local msg if runiform()",
        "* sample 10\n// bsample\n/* gen x = runiform() */",
        "gen x = 1 /// rnormal()\n    + 2 // runiform()",
        "input str30 s\nsample 10\nbsample\ngen x = rnormal()\nend",
        "mata: runiform()\npython: rnormal()",
        "mata:\nsample 10\nend\npython:\nbsample\nend",
        "program define draw\n    gen x = runiform()\nend\nset seed 42\ndraw",
    ] {
        assert!(warnings(source).is_empty(), "{source}");
    }
}

#[test]
fn simulate_own_seed_does_not_cause_an_incorrect_inner_command_warning() {
    for prefix in ["simul", "simulate"] {
        let source =
            format!("{prefix} mean=r(mean), reps(2) seed(42): summarize mpg if runiform() < .5");
        assert!(warnings(&source).is_empty());
    }
}
