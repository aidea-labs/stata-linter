use stata_lint::{Severity, lint, lint_with_style};

fn warnings(source: &str) -> Vec<usize> {
    let syntax = lint(source);
    assert!(!syntax.iter().any(|d| d.code == "ST022"));
    lint_with_style(source)
        .into_iter()
        .filter(|f| f.diagnostic.code == "ST022")
        .map(|finding| {
            assert_eq!(finding.diagnostic.severity, Severity::Warning);
            assert!(finding.diagnostic.message.contains("Local macro"));
            assert!(finding.edit.is_none());
            finding.diagnostic.offset
        })
        .collect()
}

#[test]
fn separates_the_file_and_each_program_even_with_matching_depths() {
    let source = r#"local outside 1
cap prog def first
    local inside 2
    di "文件 `outside'" `inside'
end
program second
    di `"`inside' `"`outside'"'"'
end
di `inside' `outside'"#;
    let positions = |name: &str, n| source.match_indices(name).nth(n).unwrap().0;
    assert_eq!(
        warnings(source),
        [
            positions("`outside'", 0),
            positions("`inside'", 1),
            positions("`outside'", 1),
            positions("`inside'", 2),
        ]
    );
}

#[test]
fn checks_references_before_the_first_assignment_in_logical_command_order() {
    for source in [
        "di \"价格 `单位'`单位'\"\r\nqui loc /* note */ 单位 1\r\ndi `单位'",
        "#delimit ;\ndi `\"价格\n`单位'`单位'\"'; local 单位 = 1; di `单位';",
        "local 单位 0\npr def p\n    di ///\n        `单位' `单位'\n    local 单位 : word 1 of x\n    di `单位'\nend\ndi `单位'",
        "local 单位 = `单位' + `单位'\nlocal 单位 = `单位' + 1",
    ] {
        let expected: Vec<_> = source
            .match_indices("`单位'")
            .take(2)
            .map(|(offset, _)| offset)
            .collect();
        assert_eq!(warnings(source), expected, "{source}");
    }
}

#[test]
fn local_bindings_shadow_names_in_other_programs_and_survive_braces() {
    for (body, names) in [
        ("if ok {\n    local id 2\n}\nlocal id = `id' + 1", "id"),
        ("args lhs rhs", "lhs rhs"),
        ("tempvar x y\ntempname obj\ntempfile file", "x y obj file"),
        ("gettoken first rest : 0", "first rest"),
        (
            "marksample touse\nunab vars : *\nlevelsof group, local(ids)",
            "touse vars ids",
        ),
        (
            "syntax varlist(min=2 numeric) [if] [in] [pw] [, Title(string asis) ///\n   GENerate(name) noCONStant *]",
            "varlist if in weight exp title generate constant options",
        ),
        (
            "syntax anything(name=expr id=\"x\") using, DOF(integer 10) [Robust]",
            "expr using dof robust",
        ),
        ("syntax newvarname", "varlist typlist"),
        ("syntax name(name=model)", "model"),
        (
            "foreach x in 1 2 {\n    forval i = 1/3 {\n        di `x' `i'\n    }\n}",
            "x i",
        ),
    ] {
        let refs = names
            .split_whitespace()
            .map(|name| format!("`{name}'"))
            .collect::<Vec<_>>()
            .join(" ");
        let source = format!("args {names}\nprogram test\n{body}\ndi {refs}\nend\ndi {refs}");
        assert!(warnings(&source).is_empty(), "{source}");
    }
}

#[test]
fn only_matching_loop_headers_define_a_local() {
    let check = |header: &str, defines: bool| {
        let source = format!("cap {header} {{\n    di `i'\n}}\nlocal i later");
        let expected: Vec<_> = (!defines)
            .then(|| source.find("`i'").unwrap())
            .into_iter()
            .collect();
        assert_eq!(warnings(&source), expected, "{header}");
    };
    check("foreach i in 1 2", true);
    check("foreach i of numlist 1 2", true);
    for name in [
        "forv",
        "forva",
        "forval",
        "forvalu",
        "forvalue",
        "forvalues",
    ] {
        check(&format!("{name} i = 1/2"), true);
        check(&format!("{name} i in 1 2"), false);
        check(&format!("{name} i of numlist 1 2"), false);
    }
    for name in ["for", "fore", "forea", "foreac", "foreach2"] {
        check(&format!("{name} i in 1 2"), false);
    }
    for header in ["for i = 1/2", "foreach i = 1/2", "forv i =", "foreach i of"] {
        check(header, false);
    }
}

#[test]
fn syntax_parameter_types_and_sources_are_not_declarations() {
    let source = r#"program test
    syntax varlist(numeric) [, TITLE(string) REPS(integer 10)]
    gettoken first rest : source
end
di `numeric' `string' `integer' `source' `title' `first'"#;
    assert_eq!(
        warnings(source),
        ["`title'", "`first'"].map(|name| source.find(name).unwrap())
    );
}

#[test]
fn skips_unknown_names_positional_arguments_and_computed_or_escaped_references() {
    let source = r#"local name x
local i 1
program test
    di `unknown' `Name' `0' `1' `12' `*' $name ${name}
    di ``name'' `name`i'' "${root`i'} `name`i'' \`name'" \`name'
    di `macval(name)' `++i' `i++' `r(name)'
    local part`id' 1
    local `var'_tail 2
end
di `part' `_tail' `unknown'"#;
    assert!(warnings(source).is_empty());
}

#[test]
fn ignores_comments_data_and_embedded_languages_in_both_passes() {
    let source = r#"local x 1
program test
    * `x' ///
    `x'
    di 1 /// `x'
        + 2 /* `x' */ // `x'
    input str10 text
    `x'
    local fake 0
    end
    mata: `x'
    python: print("`x'")
    mata:
        local ghost 0
        `x'
    end
    python:
        print("`x'")
    end
    // local comment 1
    display "local quoted 1"
end
di `ghost' `fake' `comment' `quoted'"#;
    assert!(warnings(source).is_empty(), "{source}");
}
