mod common;
use common::*;
use std::fmt::Write;

#[test]
fn one_representative_per_group_of_ten_thousand_functions() {
    let mut source = String::new();
    for i in 0..10_000 {
        writeln!(source, "fn copy_{i}(n: Int) {{ (n + 3) * 5 - 7 }}").unwrap();
    }
    let report = stdin(&source, &["--only", "EL103", "--limit", "1"], 0);
    let review = stdin(&source, &["--review", "--limit", "1"], 0);
    assert_eq!(report["diagnostics"], review["diagnostics"]);
    assert_eq!(report["summary"], review["summary"]);
    assert_eq!(ids(&report), ["EL103"]);
    assert_eq!(report["summary"]["total"], 9_999);
    assert_eq!(report["summary"]["omitted"], 9_998);
    assert_eq!(report["skipped"]["EL103"], 0);
    assert_eq!(location(&report, 0)["start"]["line"], 2);
    assert_eq!(
        report["diagnostics"][0]["related"][0]["location"]["start"]["line"],
        1
    );
}

#[test]
fn nested_expressions_keep_source_positions() {
    let depth = if cfg!(debug_assertions) { 200 } else { 1_000 };
    let source = format!(
        "fn nested(b: Bool) -> Int {{ {}todo(){} }}",
        "if b { ".repeat(depth),
        " } else { 0 }".repeat(depth)
    );
    let report = stdin(&source, &["--review"], 1);
    let rules = ids(&report);
    assert_eq!(rules.len(), depth + 1);
    assert_eq!(rules[0], "EL407");
    // Every inner "if b" is true given its parent. Each diagnostic
    // must point at its own token, even in an extremely deep chain.
    for (i, (offset, _)) in source.match_indices("if b").enumerate().skip(1) {
        assert_eq!(rules[i], "EL611");
        assert_eq!(location(&report, i)["start"]["byte"], offset + 3);
    }
    assert_eq!(rules[depth], "EL001");
    assert_eq!(
        location(&report, depth)["start"]["byte"],
        source.find("todo()").unwrap()
    );
    assert_eq!(report["skipped"]["EL103"], 0);
}
