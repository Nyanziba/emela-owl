//! Vary a single token or binding at a time. Pair each example with a near
//! miss so a rule that fires on every expression of that shape fails too.
mod common;

use common::*;
use std::fmt::Write;

#[test]
fn branch_pairs_cover_the_binary_and_unary_operators() {
    let mut source = String::from("fn inc(n: Int) { n + 1 }\nfn dec(n: Int) { n - 1 }\n");
    let pairs = [
        ("x + y", "x - y"),
        ("x - y", "x + y"),
        ("x * y", "x / y"),
        ("x / y", "x % y"),
        ("x % y", "x * y"),
        ("x == y", "x != y"),
        ("x != y", "x == y"),
        ("x < y", "x <= y"),
        ("x <= y", "x < y"),
        ("x > y", "x >= y"),
        ("x >= y", "x > y"),
        ("a && b", "a || b"),
        ("a || b", "a && b"),
        ("x |> inc", "x |> dec"),
        ("!a", "!b"),
        ("-x", "-y"),
    ];
    let mut expected = vec![];
    for (i, (left, changed)) in pairs.iter().enumerate() {
        for (variant, right) in [left, changed].into_iter().enumerate() {
            let name = format!("compare_{i}_{variant}");
            writeln!(source, "fn {name}(x: Int, y: Int, a: Bool, b: Bool) {{").unwrap();
            writeln!(source, "  if a {{ {left} }} else {{ # 比較").unwrap();
            if variant == 0 {
                expected.push(source.lines().count() as u64);
            }
            writeln!(source, "    {right}\n  }}\n}}").unwrap();
        }
    }
    for text in [source.clone(), source.replace('\n', "\r\n")] {
        let r = stdin(&text, &["--only", "EL005"], 1);
        let lines: Vec<_> = r["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| {
                let loc = &d["location"];
                let offset = loc["start"]["byte"].as_u64().unwrap() as usize;
                assert!(text[offset..].starts_with("{ # 比較"));
                loc["start"]["line"].as_u64().unwrap()
            })
            .collect();
        assert_eq!(lines, expected);
    }
}

#[test]
fn panic_needs_the_resolved_builtin_and_the_exact_message() {
    let mut src = String::new();
    let mut lines = vec![];
    for (i, marker) in [
        "TODO",
        "Not implemented",
        " Not Yet Implemented ",
        "unimplemented",
    ]
    .into_iter()
    .enumerate()
    {
        for (j, msg) in [marker.to_owned(), format!("{marker} in this environment")]
            .iter()
            .enumerate()
        {
            for (k, call) in [
                format!("panic(\"{msg}\")"),
                format!("\"{msg}\" |> panic"),
                format!("\"{msg}\" |> panic()"),
            ]
            .iter()
            .enumerate()
            {
                writeln!(src, "fn check_{i}_{j}_{k}() -> Int {{ {call} }}").unwrap();
                if j == 0 {
                    lines.push(src.lines().count() as u64);
                }
            }
        }
    }
    src.push_str(
        r#"
fn dynamic(s: String) -> Int { "todo#{s}" |> panic }
fn shadow() {
  fn panic(s: String) { s }
  "todo" |> panic()
}
"#,
    );
    let r = stdin(&src, &["--only", "EL102"], 0);
    let actual: Vec<_> = r["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["location"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(actual, lines);
}

#[test]
fn review_only_checks_are_individually_selectable_and_locate_the_evidence() {
    let src = r#"
@test
fn code_in_a_value() { || assert False }
fn label(flag: Bool) {
  flag match {
    True -> "same"
    False -> "same"
  }
}
"#;
    assert!(ids(&stdin(src, &[], 0)).is_empty());
    assert_eq!(ids(&stdin(src, &["--only", "EL105"], 0)), ["EL105"]);
    assert_eq!(
        ids(&stdin(src, &["--review", "--ignore", "EL105"], 0)),
        ["EL106"]
    );
    for (flags, code) in [("--review", 0), ("--deny-review", 1)] {
        let report = stdin(src, &[flags], code);
        assert_eq!(ids(&report), ["EL105", "EL106"]);
        assert_eq!(report["summary"]["blocking"], if code == 0 { 0 } else { 2 });
        assert_eq!(location(&report, 0)["start"]["line"], 3);
        let check = &report["diagnostics"][0]["related"][0];
        assert_eq!(check["role"], "uninvoked_function");
        let at = &check["location"];
        let start = at["start"]["byte"].as_u64().unwrap() as usize;
        let end = at["end"]["byte"].as_u64().unwrap() as usize;
        assert_eq!(&src[start..end], "|| assert False");
        let related = &report["diagnostics"][1]["related"];
        for (idx, role) in ["first_result", "same_result"].iter().enumerate() {
            assert_eq!(related[idx]["role"], *role);
            assert_eq!(related[idx]["location"]["start"]["line"], 6 + idx);
        }
    }
}
