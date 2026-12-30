//! Review is an explicit request for evidence, not a change in CI policy.
mod common;
use common::*;
use std::path::Path;

fn cases(group: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("cases/review")
        .join(group)
}

#[test]
fn review_and_ai_review_select_every_available_optional_rule_without_blocking() {
    let target = cases("findings");
    let original = path(&target, &[], 0);
    assert_eq!(original["active_rules"].as_array().unwrap().len(), 6);
    assert!(ids(&original).is_empty());
    assert!(original.get("baseline").is_none() && original.get("complexity").is_none());
    let review = path(&target, &["--review"], 0);
    assert_eq!(review, path(&target, &["--ai-review"], 0));
    assert_eq!(review, path(&target, &["--review", "--ai-review"], 0));
    let active = review["active_rules"].as_array().unwrap();
    assert_eq!(active.len(), 85);
    assert!(
        !active
            .iter()
            .any(|r| r.as_str().unwrap().starts_with("EL5"))
    );
    assert_eq!(review["summary"]["review"], 28);
    assert_eq!(review["summary"]["blocking"], 0);
    let denied = path(&target, &["--deny-review"], 1);
    assert_eq!(ids(&review), ids(&denied));
    assert_eq!(denied["summary"]["blocking"], 28);
    assert_eq!(denied["summary"]["review"], 28);
    let selected = path(&target, &["--only", "EL201,EL217", "--review"], 0);
    assert_eq!(ids(&selected), ["EL217", "EL201"]);
    let ignored = path(
        &target,
        &["--review", "--ignore", "EL201,EL217", "--limit", "3"],
        0,
    );
    assert_eq!(ignored["ignored"]["EL201"], 1);
    assert_eq!(ignored["ignored"]["EL217"], 1);
    assert_eq!(ignored["summary"]["omitted"], 23);
    assert_eq!(ids(&ignored).len(), 3);
}

#[test]
fn requested_but_unavailable_git_checks_are_not_silent() {
    for flags in [
        &["--only", "EL501"][..],
        &["--only", "EL001,EL507"],
        &["--diff", "HEAD"],
    ] {
        let r = stdin("fn foo() { 1 }", flags, 2);
        assert_eq!(ids(&r), ["CLI001"]);
    }
    let plain = run(cmd().args(["--review", "-"]), b"fn main() { () }");
    assert!(plain.status.success());
    assert!(
        String::from_utf8(plain.stdout)
            .unwrap()
            .contains("Git comparison not run")
    );
    // No Git process is needed for a normal review even in an empty PATH.
    let r = json(
        cmd()
            .env("PATH", "")
            .args(["--review", "--json"])
            .arg(cases("near_miss"))
            .output()
            .unwrap(),
        0,
    );
    assert!(ids(&r).is_empty());
}

#[test]
fn metrics_are_not_diagnostics_and_local_decisions_are_counted_once() {
    let src = r#"
fn outer(n: Int) -> Int {
  fn inner(x: Int) -> Int {
    if x > 0 && x < 4 { 1 } else if x == 4 { 2 } else { 3 }
  }
  if n == 1 { inner(n) } else { 9 }
}
fn nested(b: Bool) {
  if b { if b { if b { if b { if b { 1 } else { 2 } } else { 3 } } else { 4 } } else { 5 } } else { 6 }
}
"#;
    let report = stdin(src, &["--complexity"], 0);
    assert!(ids(&report).is_empty());
    let metrics = report["complexity"].as_array().unwrap();
    assert_eq!(metrics.len(), 3);
    for (row, (name, d, n)) in
        metrics
            .iter()
            .zip([("outer", 1, 1), ("inner", 3, 1), ("nested", 5, 5)])
    {
        assert_eq!(row["name"], name);
        assert_eq!(row["decisions"], d);
        assert_eq!(row["max_nesting"], n);
        assert_eq!(row["location"]["path"], "stdin.emel");
    }
    let review = stdin(src, &["--complexity", "--review"], 0);
    assert_eq!(review["complexity"], report["complexity"]);
    // Each inner guard repeats a boolean the outer branch established.
    assert_eq!(ids(&review), ["EL407", "EL611", "EL611", "EL611", "EL611"]);
    assert_eq!(
        ids(&stdin(src, &["--only", "EL407", "--deny-review"], 1)),
        ["EL407"]
    );
}

#[test]
fn indirect_failure_and_boundary_tests_invalidate_missing_case_claims() {
    let source = r#"
error Negative
fn price(n: Int) -> Int fails Negative {
  if n < 0 { fail Negative }
  if n < 5 { n } else { n - 1 }
}
fn rejects(n: Int) -> Bool {
  { _ = price(n)
    False } escape { Negative -> True }
}
fn check_other() {
  assert rejects(-1)
  assert price(5) == 4
}
@test
fn prices() {
  assert price(2) == 2
  assert price(6) == 5
  check_other()
}
"#;
    let flags = ["--only", "EL213,EL214"];
    assert!(ids(&stdin(source, &flags, 0)).is_empty());
    let direct = source.replace("  check_other()\n", "");
    assert_eq!(ids(&stdin(&direct, &flags, 0)), ["EL213", "EL214"]);
}

#[test]
fn handler_inputs_are_part_of_test_identity() {
    let source = r#"
effect Cost { fn amount() -> Int }
handler Fixed(n: Int): Cost {
  init(n: Int) { Self(n:) }
  fn amount() { self.n }
}
@test
fn first() { with price = Fixed(8) { assert price.amount() > 1 } }
@test
fn different() { with price = Fixed(7) { assert price.amount() > 1 } }
@test
fn same() {
  # Formatting and comments alone do not make a new case.
  with price = Fixed(8) {
    assert price.amount() > 1
  }
}
"#;
    let r = stdin(source, &["--only", "EL212"], 0);
    assert_eq!(ids(&r), ["EL212"]);
    assert_eq!(location(&r, 0)["start"]["line"], 12);
    assert_eq!(
        r["diagnostics"][0]["related"][0]["location"]["start"]["line"],
        8
    );
}

#[test]
fn callbacks_recursion_and_aliases_do_not_prove_misleading_oracles() {
    let s = r#"
fn add(a: Int, b: Int) { a + b }
fn combine(x: Int) { x + 1 }
fn check(n: Int) { assert n > 0 }
fn run(f: fn(Int) -> (), n: Int) { f(n) }
fn recursive(n: Int) -> () { if n < 0 { check(n) } else { recursive(n - 1) } }
@test
fn independent() {
  assert add(1, 2) == add(2, 1)
  assert combine(combine(1)) != combine(1)
}
@test
fn callback() { run(check, 2) }
@test
fn cycle() { recursive(3) }
@test
fn real_alias() {
  item = combine(5)
  again = item
  expected = again
  assert item == expected
}
@test
fn same_calls() {
  expect = add(b: 2, a: 7)
  assert add(7, 2) == expect
}
"#;
    let r = stdin(s, &["--only", "EL211,EL215,EL216,EL217"], 0);
    assert_eq!(ids(&r), ["EL217", "EL211"]);
}

#[test]
fn tuple_lambda_binders_and_independent_closures_are_not_loop_invariants() {
    let s = r#"
import Std.Array
fn transform(x: Int, y: Int) { x * y }
fn rows(xs: List[(Int, Int)], other: List[Int]) {
  xs.map(|(a, b)| {
    c = transform(a, b)
    row = Array.from_list([a, b])
    d = List.length(other)
    (c, d, row)
  })
}
fn deferred(xs: List[Int]) {
  || List.length(xs)
}
fn fold_pairs(xs: List[(Int, Int)]) {
  xs.fold((0, 1), |(lo, hi), (a, b)| {
    c = transform(lo, b)
    (a + c, hi + b)
  })
}
"#;
    let r = stdin(s, &["--only", "EL401,EL403,EL406"], 0);
    assert_eq!(ids(&r), ["EL403"]);
    assert_eq!(location(&r, 0)["start"]["line"], 8);
}

#[test]
fn forwarding_chain_is_one_review_and_independent_single_selection_still_works() {
    let source = r#"
fn first(x: Int) -> Int { middle(x) }
fn middle(y: Int) -> Int { last(y) }
fn last(z: Int) -> Int { calculate(z) }
fn calculate(n: Int) -> Int { n * 7 }
fn ping(n: Int) -> Int { pong(n) }
fn pong(n: Int) -> Int { ping(n) }
"#;
    let r = stdin(source, &["--only", "EL104,EL205"], 0);
    assert_eq!(ids(&r), ["EL205"]);
    assert_eq!(location(&r, 0)["start"]["line"], 2);
    assert_eq!(
        ids(&stdin(source, &["--only", "EL104"], 0)),
        ["EL104", "EL104", "EL104"]
    );
}

#[test]
fn explicit_parameter_intent_or_function_value_is_not_a_fixed_stub() {
    let src = r#"
fn zero(_input: Int) -> Int { 0 }
fn custom(value: Int) -> Int { 0 }
fn rows(xs: List[Int]) { xs.map(custom) }
## 常に 12 を返す。
fn rate() { 13 }
## Returns 0 if no match.
fn fallback() { 1 }
"#;
    let r = stdin(src, &["--only", "EL201,EL208"], 0);
    assert_eq!(ids(&r), ["EL208"]);
    assert_eq!(
        r["diagnostics"][0]["related"][0]["role"],
        "documented_value"
    );
}

#[test]
fn one_use_generics_need_direct_forwarding_and_a_concrete_caller() {
    let src = r#"
fn direct[A](item: A) -> A { item }
fn singleton[A](item: A) -> List[A] { [item] }
fn pick[A](n: Int, a: A, b: A) -> A { if n > 2 { a } else { b } }
fn generic[A](n: A) -> A { n }
pub fn public[V](item: V) -> V { generic(item) }
fn used() { (direct(4), singleton("once"), pick(2,7,8)) }
"#;
    let r = stdin(src, &["--only", "EL206"], 0);
    assert_eq!(ids(&r), ["EL206", "EL206"]);
    for d in r["diagnostics"].as_array().unwrap() {
        assert_eq!(d["related"][0]["role"], "only_call");
    }
}

#[test]
fn constant_guards_and_nullary_pure_calls() {
    let src = r#"
fn value() -> Int { 3 }
@test
fn conditional() {
  enabled = True
  if enabled { assert value() == 3 }
}
@test
fn derived_expected_value() {
  actual = value()
  assert actual == value()
}
"#;
    let r = stdin(src, &["--only", "EL211,EL215"], 0);
    assert_eq!(ids(&r), ["EL211"]);
}

#[test]
fn option_reconstruction_and_immediate_unwrap_exclude_non_identity_arms() {
    let src = r#"
fn unwrap(n: Int) { Some(n) match {
  Some(v) -> v
  None -> 0
} }
fn preserve(n: Option[Int]) { n match {
  Some(v) -> Some(v)
  None -> None
} }
fn adjust(n: Option[Int]) { n match {
  Some(v) -> Some(v + 1)
  None -> None
} }
fn fallback(n: Option[Int]) { n match {
  Some(v) -> v
  None -> 0
} }
"#;
    let r = stdin(src, &["--only", "EL309"], 0);
    assert_eq!(ids(&r), ["EL309", "EL309"]);
    assert_eq!(location(&r, 0)["start"]["line"], 2);
    assert_eq!(location(&r, 1)["start"]["line"], 6);
}

#[test]
fn loop_forms_keep_binders_and_string_accumulators_distinct() {
    let src = r##"
fn grow(n: Int, text: String) -> String {
  if n <= 0 { text } else { grow(n - 1, String.append(text, "-")) }
}
fn labels(n: Int) -> String {
  loop render(i: n, acc: "") -> String {
    if i <= 0 { acc } else { render(i - 1, "#{acc}*") }
  }
}
fn replace(n: Int, text: String) -> String {
  if n <= 0 { text } else { replace(n - 1, "#{n}*") }
}
"##;
    let r = stdin(src, &["--only", "EL405"], 0);
    assert_eq!(ids(&r), ["EL405", "EL405"]);
    assert_eq!(location(&r, 0)["start"]["line"], 3);
    assert_eq!(location(&r, 1)["start"]["line"], 7);
    #[cfg(not(feature = "emela-0-29"))]
    {
        let r = stdin(
            r#"import Std.Seq
fn double(n: Int) -> Int { n * 2 }
fn check(values: List[Int], other: List[Int]) {
  for n <- Seq.from_list(values) {
    levels = [2, 3]
    total = List.length(other)
    changed = double(n)
    assert changed > total + List.length(levels)
  }
}"#,
            &["--only", "EL401,EL403", "--complexity"],
            0,
        );
        assert_eq!(ids(&r), ["EL401", "EL403"]);
        assert_eq!(r["complexity"][1]["decisions"], 1);
        assert_eq!(r["complexity"][1]["max_nesting"], 1);
    }
}

#[test]
fn constant_fallback_includes_negative_decimals_but_requires_multiple_errors() {
    let src = r#"
error Missing
error Invalid
fn fixed(n: Int) -> Float { -1.25 }
fn empty(n: Int) -> List[Int] { [] }
fn parse(n: Int) -> Float fails Missing | Invalid {
  if n < 0 { fail Invalid }
  if n == 0 { fail Missing }
  3.0
}
fn both(n: Int) { parse(n) escape { _ -> -2.5 } }
fn single(n: Int) -> Float fails Missing {
  if n < 0 { fail Missing }
  2.0
}
fn expected(n: Int) { single(n) escape { _ -> -2.5 } }
"#;
    let r = stdin(src, &["--only", "EL201,EL301"], 0);
    assert_eq!(ids(&r), ["EL201", "EL201", "EL301"]);
    assert_eq!(location(&r, 2)["start"]["line"], 11);
}

#[test]
fn user_types_named_like_the_standard_library_are_not_builtins() {
    let src = r#"
effect State { fn get() -> Int }
handler Meter(n: Int): State {
  init(n: Int) { Self(n:) }
  fn get() { self.n }
}
fn read(n: Int) -> Int { with state = Meter(n) { state.get() } }
fn from_list(xs: List[Int]) { xs.reverse() }
fn to_list(xs: List[Int]) { xs.reverse() }
fn pair(xs: List[Int]) { to_list(from_list(xs)) }
fn map(xs: List[Int], f: fn(Int) -> Int) { f(xs.length()) }
fn once(xs: List[Int]) {
  map(xs, |n| {
    total = List.length(xs)
    total + n
  })
}
"#;
    assert!(ids(&stdin(src, &["--only", "EL304,EL403,EL404"], 0)).is_empty());
}

#[test]
fn mutable_effect_calls_and_fallible_calls_are_not_shared() {
    let src = r#"
effect Random { fn read() -> Int }
fn next(n: Int) -> Int uses { Random } {
  random <- Random
  random.read() + n
}
fn both() -> Int uses { Random } {
  a = next(10)
  b = next(10)
  a + b
}
error Missing
fn find(n: Int) -> Int fails Missing { if n < 0 { fail Missing }
  n * n
}
fn checked(xs: List[Int], n: Int) -> List[Int] fails Missing {
  a = find(n)
  b = find(n)
  xs.map(|v| {
    c = find(n)
    a + b + c + v
  })
}
"#;
    assert!(ids(&stdin(src, &["--only", "EL402,EL403"], 0)).is_empty());
}
