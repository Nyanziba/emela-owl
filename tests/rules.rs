mod common;
use common::*;

#[test]
fn default_rules_use_the_compiler_and_do_not_scan_text() {
    let report = stdin(
        r#"
# @test fn bogus() { assert True }
fn text() { "peek at todo() and assert True" }
fn unfinished() -> String { todo() }
fn inner() {
  fn todo() { 42 }
  assert todo() == 42
}
fn nested() -> Int {
  f = || todo()
  f()
}
@test
fn tautology() {
  x = 3
  assert True
  assert (x == x)
  assert 1 == 0x1
  assert "verified" == "verified"
  assert False == False
}
@test
fn no_work() {
  # there is no code here
}
@test
fn only_unit() { () }
@test
fn bad_condition() { 1 == 2 }
@test
fn returning_false() { False }
fn branches(b: Bool) {
  if b { 5 } else {
    # different formatting
    5
  }
}
"#,
        &[],
        1,
    );
    assert_eq!(
        ids(&report),
        [
            "EL001", "EL001", "EL002", "EL002", "EL002", "EL002", "EL002", "EL003", "EL003",
            "EL004", "EL004", "EL005"
        ],
        "{report}"
    );
    for d in report["diagnostics"].as_array().unwrap() {
        assert!(d["message"].as_str().is_some_and(|s| !s.is_empty()));
        assert!(d["hint"].as_str().is_some_and(|s| !s.is_empty()));
        assert_eq!(d["source"], "emela-lint");
        assert_eq!(d["blocking"], true);
    }
    let branch = report["diagnostics"].as_array().unwrap().last().unwrap();
    assert_eq!(branch["related"][0]["role"], "other_branch");
}

#[test]
fn no_assumption_that_a_nontrivial_test_or_equality_is_vacuous() {
    let report = stdin(
        r#"
fn next() { 10 }
fn test_float(value: Float) { assert value == value }
fn test_bound[A: Eq](a: A) { assert a == a }
type Key(k: Int) derive Eq
fn test_key(a: Key) { assert a == a }
fn check() { assert False }
@test
fn helper() { check() }
@test
fn check_twice() { assert next() == next() }
@test
fn checks_and_returns() {
  assert next() == 10
  True
}
fn smoke(on: Bool) {
  if on { "a b" } else { "ab" }
}
fn reachable(b: Bool) {
  b match {
    True -> assert True
    False -> assert False
  }
}
"#,
        &["--review"],
        0,
    );
    assert!(ids(&report).is_empty(), "{report}");
}

#[test]
fn discarded_error_can_abort_an_assertion_but_an_assertion_defect_is_not_caught() {
    let src = r#"
error Bad
fn parse(text: String) -> Int fails Bad { fail Bad }
fn close() -> () fails Bad { fail Bad }
@test
fn false_success() {
  { assert parse("x") == 1 } escape { _ -> () }
}
@test
fn named_recovery() {
  { assert parse("x") == 1 } escape { Bad -> () }
}
fn cleanup() { close() escape { _ -> {} } }
fn fallback() { parse("x") escape { _ -> 0 } }
fn propagate() { close() escape { _ -> fail Bad } }
fn cannot_fail() { { assert False } escape { _ -> () } }
effect Scope {
  fn read() -> Int
}
handler Local: Scope {
  release { close() escape { _ -> () } }
  fn read() { 0 }
}
"#;
    let report = stdin(src, &["--review"], 1);
    assert_eq!(ids(&report), ["EL006", "EL101"], "{report}");
    assert_eq!(report["diagnostics"][0]["related"][0]["role"], "assertion");
    let default = stdin(src, &[], 1);
    assert_eq!(ids(&default), ["EL006"]);
}

#[test]
fn recovery_in_a_closure_does_not_make_the_outer_test_vacuous() {
    let report = stdin(
        r#"
error Broken
fn load() -> Int fails Broken { fail Broken }
@test
fn deferred() {
  f = || { assert load() == 8 } escape { _ -> () }
  f()
}
@test
fn later_failure() {
  {
    assert 1 == 2
    _ = load()
  } escape { _ -> () }
}
"#,
        &["--review"],
        0,
    );
    assert_eq!(ids(&report), ["EL101", "EL101"]);
}

#[test]
fn literal_placeholders_are_separate_from_defects() {
    let report = stdin(
        r#"
fn waiting() -> Int { panic("  NoT Implemented ") }
fn fail_here() -> Int { panic("TODO") }
fn invariant() { panic("not implemented for negative input") }
fn dynamic(s: String) { panic(s) }
fn ordinary() {
  fn panic(s: String) { s }
  panic("TODO")
}
fn missing(b: Bool) -> Int { if b { todo() } else { todo() } }
"#,
        &["--review"],
        1,
    );
    assert_eq!(ids(&report), ["EL102", "EL102", "EL001", "EL001"]);
}

#[test]
fn same_branch_requires_the_same_structure_and_preserves_the_condition() {
    let report = stdin(
        r#"
fn choose(yes: Bool, n: Int) {
  if yes {
    x = n + 1
    x * 2
  } else {
    x=n + 1 # cost
    x * 2
  }
}
fn mixed(yes: Bool, more: Bool) {
  if yes { 1 } else if more { 1 } else { 2 }
}
"#,
        &[],
        1,
    );
    assert_eq!(ids(&report), ["EL005"]);
    assert!(
        report["diagnostics"][0]["hint"]
            .as_str()
            .unwrap()
            .contains("condition")
    );
}

#[test]
fn negative_integers_are_compared_by_value_and_float_checks_are_preserved() {
    let report = stdin(
        r#"
fn signed() {
  assert -1 == -0x1
  assert -0 == 0
  assert -12 == 12
  assert -1.0 == -1.0
}
"#,
        &[],
        1,
    );
    assert_eq!(ids(&report), ["EL002", "EL002"]);
    assert_eq!(location(&report, 0)["start"]["line"], 3);
    assert_eq!(location(&report, 1)["start"]["line"], 4);
}

#[test]
fn a_failure_before_the_check_can_bypass_it_even_with_separate_statements() {
    let source = r#"
error Bad
fn read() -> Int fails Bad { fail Bad }
@test
fn checked() {
  {
    n = read()
    assert n == 42
  } escape { _ -> () }
}
"#;
    let report = stdin(source, &["--review"], 1);
    assert_eq!(ids(&report), ["EL006"]);
    assert_eq!(
        report["diagnostics"][0]["related"][0]["location"]["start"]["line"],
        8
    );
    let recovery_only = stdin(source, &["--only", "EL101"], 0);
    assert_eq!(ids(&recovery_only), ["EL101"]);
}

#[test]
fn explicit_branch_selection_does_not_require_the_todo_rule() {
    let src = "fn f(b: Bool) -> Int { if b { todo() } else { todo() } }";
    let default = stdin(src, &[], 1);
    assert_eq!(ids(&default), ["EL001", "EL001"]);
    let branches = stdin(src, &["--only", "EL005"], 1);
    assert_eq!(ids(&branches), ["EL005"]);
}

// The dev compiler's optimizer currently rejects this after typechecking.
// A static checker must neither run the optimizer nor report a clean test.
#[test]
fn a_failing_match_subject_can_bypass_all_assertions() {
    let source = r#"
error Missing

fn open() -> Int fails Missing { fail Missing }

@test
fn failure_in_the_subject() {
  {
    open() match {
      0 -> assert 2 < 3
      _ -> assert 4 < 5
    }
  } escape { _ -> () }
}
"#;
    let report = stdin(source, &["--review"], 1);
    assert_eq!(ids(&report), ["EL006"]);
    assert_eq!(report["diagnostics"][0]["related"][0]["role"], "assertion");
}
