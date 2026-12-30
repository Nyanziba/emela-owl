//! Every new static rule has a typed positive and a near miss. Git pairs
//! are exercised in diff.rs, with a real local history and no remote.
mod common;
use common::*;
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

const PIN: &str = if cfg!(feature = "emela-0-29") {
    "v029"
} else {
    "next"
};

fn root(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("cases/advanced")
        .join(name)
}
type Marker = (String, String, u64);

fn markers(dir: &Path, tag: &str) -> Vec<Marker> {
    let mut files = vec![dir.join("Pome.toml")];
    for file in fs::read_dir(dir.join("src")).unwrap() {
        files.push(file.unwrap().path());
    }
    let mut out = Vec::new();
    for file in files {
        let name = file
            .strip_prefix(dir)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/");
        for (i, line) in fs::read_to_string(&file).unwrap().lines().enumerate() {
            if let Some((_, ids)) = line.split_once(tag) {
                for id in ids.split_whitespace() {
                    out.push((
                        id.to_string(),
                        name.clone(),
                        if name == "Pome.toml" {
                            0
                        } else {
                            (i + 1) as u64
                        },
                    ));
                }
            }
        }
    }
    out.sort();
    out
}
fn actual(r: &Value) -> Vec<Marker> {
    let mut out: Vec<_> = r["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["id"].as_str().unwrap().to_owned(),
                d["location"]["path"].as_str().unwrap().to_owned(),
                d["location"]["start"]["line"].as_u64().unwrap_or(0),
            )
        })
        .collect();
    out.sort();
    out
}

fn inspect(dir: &Path, options: &[&str], code: i32) -> Value {
    let config = dir.join("emela-lint.toml");
    let mut opts = options.to_vec();
    if config.is_file() {
        opts.extend(["--config", config.to_str().unwrap()]);
    }
    path(dir, &opts, code)
}

#[test]
fn new_checks_are_opt_in_and_every_rule_has_a_counterexample() {
    let mut positive = BTreeSet::new();
    let mut negative = BTreeSet::new();
    for name in ["findings", "near_miss", PIN, "policy", "policy_ok"] {
        let dir = root(name);
        let expected = markers(&dir, "# expect ");
        let review = inspect(&dir, &["--review"], 0);
        assert_eq!(actual(&review), expected, "{name}");
        assert_eq!(review["summary"]["blocking"], 0);
        let denied = inspect(&dir, &["--deny-review"], i32::from(!expected.is_empty()));
        assert_eq!(actual(&denied), expected);
        assert_eq!(denied["summary"]["blocking"], expected.len());
        assert!(ids(&path(&dir, &[], 0)).is_empty());
        positive.extend(expected.into_iter().map(|m| m.0));
        negative.extend(markers(&dir, "# keep ").into_iter().map(|m| m.0));
    }
    let r: Value = serde_json::from_slice(
        &cmd()
            .args(["--json", "--list-rules"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let new: BTreeSet<_> = r["rules"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|x| x["id"].as_str())
        .filter(|s| s.starts_with("EL6"))
        .map(str::to_owned)
        .collect();
    assert_eq!(positive, new);
    assert_eq!(negative, new);
    assert_eq!(new.len(), 47);
}

#[test]
fn selected_checks_work_even_when_no_other_rule_is_active() {
    for name in ["findings", PIN, "policy"] {
        let dir = root(name);
        let expected = markers(&dir, "# expect ");
        for id in expected
            .iter()
            .map(|m| m.0.as_str())
            .collect::<BTreeSet<_>>()
        {
            let r = inspect(&dir, &["--only", id], 0);
            assert_eq!(r["active_rules"], serde_json::json!([id]));
            assert_eq!(
                actual(&r),
                expected
                    .iter()
                    .filter(|m| m.0 == id)
                    .cloned()
                    .collect::<Vec<_>>(),
                "{id}"
            );
        }
    }
}

#[test]
fn prerequisite_failures_are_explicit() {
    let r = stdin("fn work() { 2 }", &["--review"], 0);
    for id in [
        "EL508", "EL514", "EL651", "EL652", "EL653", "EL654", "EL655", "EL658",
    ] {
        assert!(r["unavailable_rules"][id].is_string(), "{id}");
        assert!(
            !r["active_rules"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == id)
        );
        stdin("fn work() { 2 }", &["--only", id], 2);
    }
    let tmp = tempfile::tempdir().unwrap();
    let policy = tmp.path().join("config.toml");
    for source in [
        "review = true\nunknown = 7",
        "max_public_functions=1",
        "allowed_paths = ['../outside']",
        "forbid_calls = ['Imaginary.f']",
        "review = 4",
    ] {
        fs::write(&policy, source).unwrap();
        assert!(
            ids(&path(
                &root("findings"),
                &["--config", policy.to_str().unwrap()],
                2
            ))
            .contains(&"CONFIG001")
        );
    }
}

#[test]
fn precise_arithmetic_and_short_circuiting() {
    let src = r#"
fn div(n: Int) { n == 0 && 1 / n == 5 }
fn another(n: Int) { n != 0 || 7 % n == 3 }
fn safe(n: Int) { n == 0 || 9 / n > 0 }
fn round() { (-2147483647 - 1) / -1 }
fn monotonic(n: Int) { n + 1 > n }
fn minimum() { -2147483647 - 1 }
fn float() { 1.0 / 0.0 }
fn impossible(b: Bool) { b && !b }
fn redundant(b: Bool) { b || !b }
fn decimal(x: Float) { x == x || x != 0.0 }
fn progress(n: Int) -> Int { if n == 0 { n } else { progress(n - 1) } }
"#;
    let r = stdin(src, &["--review"], 0);
    assert_eq!(ids(&r), ["EL615", "EL615", "EL617", "EL612", "EL611"]);
    assert_eq!(r["diagnostics"][0]["related"][0]["role"], "zero_path");
}

#[test]
fn detached_assertion_and_real_check_differ_even_for_a_mutated_subject() {
    for factor in [2, 3] {
        let base = format!("fn fee(n: Int) {{ n * {factor} }}\n@test\nfn check() {{");
        let bad = format!("{base}\n _ = fee(3)\n expected = 6\n assert expected == 6\n}}");
        let good = format!("{base}\n assert fee(3) == 6\n}}");
        assert_eq!(ids(&stdin(&bad, &["--review"], 0)), ["EL601"]);
        assert!(ids(&stdin(&good, &["--review"], 0)).is_empty());
    }
}

#[test]
fn failure_sentinels_and_intentional_validation_do_not_lose_results() {
    let src = r#"
error Bad
fn size(rows: Int, cols: Int) -> Int fails Bad {
  if rows < 0 { fail Bad }
  rows * cols
}
fn index(rows: Int, cols: Int, n: Int) -> Int fails Bad {
  size(rows, cols)
  size(rows, n)
}
@test
fn missing() { assert (size(-1, 0) escape { Bad -> -1 }) == -1 }
"#;
    assert!(ids(&stdin(src, &["--review"], 0)).is_empty());
}

#[test]
fn shadowing_effects_and_caller_argument_names_are_respected() {
    let src = r#"
fn area(width: Int, height: Int) { width * height }
pub fn swapped(width: Int, height: Int) { area(height, width) }
pub fn named(width: Int, height: Int) { area(height: height, width: width) }
fn square(side: Int) { area(side, side) }
fn trimmed(s: String) {
  s = String.trim(s)
  String.append(s, ".")
}
"#;
    assert_eq!(ids(&stdin(src, &["--review"], 0)), ["EL621"]);
}

#[test]
fn known_conditions_include_scalar_bounds_but_exclude_float_identity() {
    let src = r#"
fn unused(n: Int) { if 1 > 2 { n } else { n + 1 } }
fn disabled(n: Int) { if False { n } else { n + 2 } }
fn forced(n: Int) { if True { n } else { n + 3 } }
fn repeated(n: Int) { if n == n { n * 2 } else { n + 4 } }
fn full(i: UInt) -> Bool { i >= 0 }
fn never(i: UInt8) -> Bool { i > 255 }
fn finite(x: Float) -> Bool { x == x }
fn byte(i: UInt8) -> Bool { i >= 1 }
fn same(x: Int, y: Int) -> Bool { x == y }
"#;
    let mut flags = vec!["--review"];
    if cfg!(feature = "emela-0-29") {
        flags.push("--experimental-unsigned-int");
    }
    assert_eq!(
        ids(&stdin(src, &flags, 0)),
        ["EL612", "EL612", "EL611", "EL611", "EL611", "EL612"]
    );
}

#[test]
fn ownership_of_values_is_stable_across_aliases_and_changes_on_arithmetic() {
    let src = r#"
fn alias(b: Bool) {
  value = b
  value || !b
}
fn zero(n: Int) {
  d = n
  if n == 0 { 5 / d } else { 7 }
}
fn inf(n: Int) -> Int {
  k = n
  if n > 0 { inf(k) } else { 0 }
}
fn earlier(n: Int) -> Int {
  if n >= 10 { if n >= 0 { n } else { n + 1 } } else { 0 }
}
fn constant(n: Int) -> Int {
  b = False
  if b { 0 } else { n }
}
fn overflow(n: Int) -> Int {
  if n == 2147483647 { n + 1 } else { n }
}
fn countdown(n: Int) -> Int {
  k = n - 1
  if n > 0 { countdown(k) } else { 0 }
}
fn offset(n: Int) {
  d = n + 1
  if n == 0 { 5 / d } else { 7 }
}
"#;
    let r = stdin(src, &["--review"], 0);
    assert_eq!(
        ids(&r),
        ["EL611", "EL615", "EL618", "EL611", "EL612", "EL617"]
    );
    assert_eq!(r["diagnostics"][1]["related"][0]["role"], "zero_path");
    assert_eq!(
        r["diagnostics"][3]["related"][0]["role"],
        "earlier_condition"
    );
}

#[test]
fn discarded_aliases_and_derived_values_must_have_no_other_consumers() {
    let src = r#"
fn fee(n: Int) { n * 2 }
@test
fn detached() {
  actual = fee(3)
  copy = actual
  _ = copy
  expected = 6
  assert expected == 6
}
@test
fn indirect() {
  actual = fee(4)
  n = actual + 1
  assert 5 + 3 == 8
}
@test
fn observed() {
  actual = fee(3)
  copy = actual
  _ = copy
  assert actual == 6
}
@test
fn checked() {
  actual = fee(4)
  amount = actual + 1
  assert amount == 9
}
"#;
    let r = stdin(src, &["--only", "EL601"], 0);
    assert_eq!(ids(&r), ["EL601", "EL601"]);
    assert_eq!(r["diagnostics"][0]["location"]["start"]["line"], 5);
    assert_eq!(r["diagnostics"][1]["location"]["start"]["line"], 13);
}

#[test]
fn named_guards_and_short_circuit_paths_can_constrain_more_than_one_binding() {
    let src = r#"
fn guard(n: Int) {
  bad = n == 0
  if bad { 7 / n } else { 0 }
}
fn inverted(n: Int) {
  ok = n != 0
  if ok { 1 } else { 2 % n }
}
fn safe(n: Int) {
  ok = n != 0
  if ok { 9 / n } else { 1 }
}
fn restrictive(n: Int) {
  too_low = n < 0
  if too_low { if n >= 0 { n + 1 } else { n } } else { 1 }
}
fn all(n: Int) {
  x = n < 0
  y = n >= 0
  x || y
}
fn nested(n: Int) {
  if n >= 10 { if n > 0 && n >= 2 { n } else { 1 } } else { 2 }
}
fn and_test(n: Int, b: Bool) { (n == 0 && b) && 2 / n == 0 }
fn or_test(n: Int, b: Bool) { if n != 0 || b { 0 } else { 2 / n } }
fn error_path(n: Int, b: Bool) { if n == 0 && b { 5 / n } else { 3 } }
fn no_error(n: Int, b: Bool) { if n == 0 || b { 0 } else { 2 / n } }
fn choices(n: Int, b: Bool) { if n == 0 || b { 9 / n } else { 1 } }
fn unknown(n: Int, b: Bool) { if n != 0 && b { 5 } else { 9 / n } }
fn inverted_safe(n: Int, b: Bool) {
  ok = n != 0 && b
  if ok { 45 / n } else { 0 }
}
fn independent(n: Int, k: Int) {
  is_zero = n == 0
  if is_zero { 8 / k } else { 2 }
}
"#;
    let r = stdin(src, &["--review"], 0);
    assert_eq!(
        ids(&r),
        [
            "EL615", "EL615", "EL613", "EL611", "EL611", "EL615", "EL615", "EL615"
        ]
    );
    for d in r["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["id"] == "EL615")
    {
        assert_eq!(d["related"][0]["role"], "zero_path");
    }
}

#[test]
fn negation_of_signed_minimum_wraps_but_nearby_negations_are_valid() {
    let src = r#"
fn negate(n: Int) {
  if n == -2147483647 - 1 { -n } else { n }
}
fn negate2() {
  low = -2147483647 - 1
  -low
}
fn normal(n: Int) {
  if n == -2147483647 { -n } else { n * 2 }
}
fn unknown(n: Int) { -n }
"#;
    assert_eq!(
        ids(&stdin(src, &["--only", "EL617"], 0)),
        ["EL617", "EL617"]
    );
}
