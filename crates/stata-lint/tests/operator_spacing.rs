use stata_lint::{Severity, lint, lint_with_style};

fn apply(source: &str) -> String {
    let mut fixed = source.to_owned();
    let mut limit = source.len();
    for finding in lint_with_style(source).into_iter().rev() {
        let Some(edit) = finding.edit else { continue };
        let issue = finding.diagnostic;
        let span = edit.span;
        assert_eq!(issue.severity, Severity::Style);
        assert_eq!(issue.offset, span.start);
        assert!(
            span.start < limit && span.end <= limit,
            "{source:?} {issue:?}"
        );
        if issue.code == "ST017" {
            let old = &source[span.start..span.end];
            assert_ne!(old, " ");
            assert!(old.bytes().all(|b| matches!(b, b' ' | b'\t')));
            assert_eq!(edit.replacement, " ");
        }
        fixed.replace_range(span.start..span.end, &edit.replacement);
        limit = span.start;
    }
    assert!(
        lint_with_style(&fixed).iter().all(|f| f.edit.is_none()),
        "{fixed:?}"
    );
    fixed
}

#[test]
fn spaces_tabs_and_insertions_use_disjoint_original_utf8_offsets() {
    let source = "gen 变量=\tx+  2";
    assert!(lint(source).is_empty());
    let ranges: Vec<_> = lint_with_style(source)
        .into_iter()
        .map(|f| {
            assert_eq!(f.diagnostic.code, "ST017");
            let span = f.edit.unwrap().span;
            span.start..span.end
        })
        .collect();
    assert_eq!(ranges, [10..10, 11..12, 13..13, 14..16]);
    assert_eq!(apply(source), "gen 变量 = x + 2");
}

#[test]
fn binary_assignment_and_unary_operators_keep_their_roles() {
    for (source, expected) in [
        (
            "gen double price_k=price/1000",
            "gen double price_k = price / 1000",
        ),
        (
            "by id: qui replace y=-x[_n-1]+z[_n+1]^2 if x>=2",
            "by id: qui replace y = -x[_n - 1] + z[_n + 1] ^ 2 if x >= 2",
        ),
        (
            "gen y=cond(x==.a,-1.2e-3,.5E+2*-x)",
            "gen y = cond(x == .a, -1.2e-3, .5E+2 * -x)",
        ),
        (
            "assert a!=b&c~=d|!missing(x)",
            "assert a != b & c ~= d | !missing(x)",
        ),
        (
            "if -x<-2&~y {\n    di a+b\n}",
            "if -x < -2 & ~y {\n    di a + b\n}",
        ),
        (
            "while x>0 {\n    local x=`x'-1\n}",
            "while x > 0 {\n    local x = `x' - 1\n}",
        ),
        ("global a=(b+c)/(2*d)", "global a = (b + c) / (2 * d)"),
        ("egen s=rowtotal(a-b var*)", "egen s = rowtotal(a-b var*)"),
        (
            "reg y i.g##c.x a-b w* if z[_n-1]<=2 in 1/10 [pw=w*2],robust",
            "reg y i.g##c.x a-b w* if z[_n - 1] <= 2 in 1/10 [pw=w*2], robust",
        ),
    ] {
        assert_eq!(apply(source), expected);
    }
}

#[test]
fn subplots_keep_options_and_qualifiers_separate() {
    assert_eq!(
        apply("tw scatter y x if a==1, ms(o) || lfit y x if a==2 || if b>0, note(x>=2)"),
        "tw scatter y x if a == 1, ms(o) || lfit y x if a == 2 || if b > 0, note(x>=2)"
    );
    assert_eq!(
        apply(
            "graph twoway (scatter y x if f(x,2)==0, mcolor(navy)) (lfit y x if foreign==1 in 1/10 [aw=w]), title(if x==1)"
        ),
        "graph twoway (scatter y x if f(x, 2) == 0, mcolor(navy)) (lfit y x if foreign == 1 in 1/10 [aw=w]), title(if x==1)"
    );
    let sample = include_str!("../../stata-syntax/tests/fixtures/dirty.do");
    let fixed = apply(sample);
    for text in [
        "gen double price_k = price / 1000",
        "generate byte poor_repair = rep78 <= 2 if !missing(rep78)",
        "(scatter price_k mpg if foreign == 0, mcolor(navy)",
        "(scatter price_k mpg if foreign == 1, mcolor(maroon)",
        "c.mpg##i.foreign",
        "at(mpg=(15(5)35))",
    ] {
        assert!(fixed.contains(text), "{text}: {fixed}");
    }
    assert_eq!(lint(&fixed).len(), lint(sample).len());
}

#[test]
fn only_same_line_code_gaps_are_replaced() {
    for newline in ["\n", "\r\n", "\r"] {
        let source =
            "  qui  gen x=a+ /// a+b\n b /* p=q */ *c\n#d ;\ngen y=\n z-2; count if z>-1;\n#d cr";
        let expected = "qui gen x = a + /// a+b\n    b /* p=q */ * c\n#d ;\ngen y =\n    z - 2; count if z > -1;\n#d cr";
        assert_eq!(
            apply(&source.replace('\n', newline)),
            expected.replace('\n', newline)
        );
    }
}

#[test]
fn literal_text_special_syntax_and_ambiguous_operators_are_left_alone() {
    for source in [
        "local cmd gen price_k=price/1000 if x>=2",
        "glo pattern a+b",
        "loc x : display a+b",
        "version 18: local note if x>=2",
        "return local note a+b",
        "shell echo if x==2",
        "label variable x a+b",
        "di \"a+b\" `\"x==2\"' // x>=2",
        "di `=a+b'",
        "di -2.1E-3",
        "di as result -2",
        "display \"Price\" -1.2E-5",
        "di %9.2f -2",
        "di x//a+b",
        "di x+",
        "di x===y",
        "reg y i.g##c.x L(1/3).x v1-v9 x* *foo in -10/L [aw=w/2]",
        "sum x [fw=w+1] if y == 2",
        "margins foreign, at(mpg=(15(5)35))",
        "twoway (scatter y x, title(x>=2)) (lfit y x), note(if x==1)",
        "foreach x in a+b c=d {\n}",
        "input str20 text\ngen x=a+b\nend",
        "mata: x=a+b",
        "python:\nx=a+b\nend",
        "#d ;\ngen x=a+b\n#d cr",
    ] {
        let findings = lint_with_style(source);
        assert!(
            findings.iter().all(|f| f.edit.is_none()),
            "{source:?}: {findings:?}"
        );
    }
}
