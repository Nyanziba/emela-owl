mod common;
use common::*;

#[test]
fn clones_match_bindings_across_modules_and_pair_with_the_first_definition() {
    let temp = project(&[
        (
            "src/lib.emel",
            r#"
fn alpha(x: Int, y: Int) {
  n = x + y
  n * 5 - x
}
fn beta(arg: Int, other: Int) {
  # reformatted and renamed
  arg = arg + other
  arg * 5 - arg
}
"#,
        ),
        (
            "src/billing.emel",
            r#"
pub fn cost(a: Int, b: Int) -> Int {
  a1 = a + b
  a1 * 5 - a
}
fn price(a: Int, b: Int) {
  t = a + b
  t * 5 - a
}
"#,
        ),
    ]);
    let report = path(temp.path(), &["--only", "EL103"], 0);
    assert_eq!(ids(&report), ["EL103", "EL103"], "{report}");
    for diag in report["diagnostics"].as_array().unwrap() {
        let first = &diag["related"][0];
        assert_eq!(first["role"], "first_definition");
        assert_eq!(first["location"]["path"], "src/billing.emel");
        assert_eq!(first["location"]["start"]["line"], 2);
    }
}

#[test]
fn implementation_comparison_preserves_types_callees_operators_and_values() {
    let src = r#"
fn add(x: Int) { x + 1 }
fn sub(x: Int) { x - 1 }
fn first(x: Int, y: Int) { add(x + y) * 7 }
fn second(x: Int, y: Int) { sub(x + y) * 7 }
fn third(x: Int, y: Int) { add(y + x) * 7 }
fn fourth(x: Int, y: Int) { add(x - y) * 7 }
fn fifth(x: Int, y: Int) { add(x + y) * 6 }
fn ints(x: Int) { (x + 1) * 2 - 3 }
fn wide(x: Int64) { (x + 1) * 2 - 3 }
fn id[A](x: A) { x }
fn left(x: Int) {
  a: Int = id(0)
  id(a)
  x + 1
}
fn right(x: Int) {
  a: Int64 = id(0)
  id(a)
  x + 1
}
fn takes_lambda(f: fn(Int) -> Int) { f(3) }
effect Clock { fn now() -> Int }
handler Fixed: Clock { fn now() { 0 } }
fn unsupported() { with Fixed { 2 } }
"#;
    let report = stdin(src, &["--only", "EL103"], 0);
    assert!(ids(&report).is_empty(), "{report}");
    assert!(report["skipped"]["EL103"].as_u64().unwrap() > 0);
}

#[test]
fn private_wrappers_must_have_no_other_role() {
    let src = r#"
fn actual(x: Int, y: Int) { x - y }
fn thin(a: Int, b: Int) { actual(a, b) }
fn pipe(a: Int, b: Int) { a |> actual(b) }
pub fn boundary(x: Int, y: Int) -> Int { actual(x,y) }
fn swapped(x: Int, y: Int) { actual(y,x) }
fn named_swap(x: Int, y: Int) { actual(y: x,x: y) }
fn changed(x: Int, y: Int) { actual(x,y+1) }
fn recurse(x: Int) -> Int { recurse(x) }
fn passed(x: Int, y: Int) { actual(x,y) }
fn apply(f: fn(Int, Int) -> Int) { f(1, 2) }
fn caller() { apply(passed) }
type Pair(x: Int, y: Int)
fn make(x: Int, y: Int) { Pair(x:,y:) }
fn id[A](x: A) { x }
fn specialized(x: Int) { id(x) }
fn empty() { 0 }
fn no_args() { empty() }
"#;
    let report = stdin(src, &["--only", "EL104"], 0);
    assert_eq!(ids(&report), ["EL104", "EL104"], "{report}");
    for (i, line) in [3, 4].into_iter().enumerate() {
        let d = &report["diagnostics"][i];
        assert_eq!(d["location"]["start"]["line"], line);
        assert_eq!(d["related"][0]["role"], "delegate");
        assert_eq!(d["related"][0]["location"]["start"]["line"], 2);
    }
}

#[test]
fn a_method_wrapper_can_point_at_its_definition_in_another_file() {
    let temp = project(&[
        (
            "src/lib.emel",
            "import Model.{Boxed}\nfn extract(value: Boxed) { value.read() }",
        ),
        (
            "src/model.emel",
            "pub type Boxed(value: Int)\npub fn read(x: Boxed) -> Int { x.value }",
        ),
    ]);
    let report = path(temp.path(), &["--only", "EL104"], 0);
    assert_eq!(ids(&report), ["EL104"], "{report}");
    assert_eq!(
        report["diagnostics"][0]["related"][0]["location"]["path"],
        "src/model.emel"
    );
}

#[test]
fn matches_preserve_patterns_guards_and_scoped_bindings() {
    let src = r#"
fn one(v: Option[Int]) {
  v match {
    Some(n) where n > 3 -> n * 7
    Some(_) -> 0
    None -> 1
  }
}
fn twin(z: Option[Int]) {
  z match {
    Some(k) where k > 3 -> k * 7
    Some(_) -> 0
    None -> 1
  }
}
fn changed_guard(z: Option[Int]) {
  z match {
    Some(k) where k < 3 -> k * 7
    Some(_) -> 0
    None -> 1
  }
}
fn changed_pattern(z: Option[Int]) {
  z match {
    Some(k) where k > 3 -> k * 7
    None -> 0
    Some(_) -> 1
  }
}
fn pair(p: (Int, Int)) {
  (x, y) = p
  (x + 1) * y
}
fn other(p: (Int, Int)) {
  (first, second) = p
  (first + 1) * second
}
fn reversed(p: (Int, Int)) {
  (first, second) = p
  (second + 1) * first
}
fn head(xs: List[Int]) {
  xs match {
    [n, ..] -> n * 7 + 3
    [] -> 0
  }
}
fn start(ys: List[Int]) {
  ys match {
    [v, ..] -> v * 7 + 3
    [] -> 0
  }
}
"#;
    assert_duplicates(src, &["twin", "other", "start"]);
}

fn assert_duplicates(src: &str, names: &[&str]) {
    let report = stdin(src, &["--only", "EL103"], 0);
    assert_eq!(report["skipped"]["EL103"], 0, "{report}");
    let found: Vec<_> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            let span = &d["location"];
            let start = span["start"]["byte"].as_u64().unwrap() as usize;
            let end = span["end"]["byte"].as_u64().unwrap() as usize;
            &src[start..end]
        })
        .collect();
    assert_eq!(found, names);
}

#[test]
fn comparison_keeps_closure_captures_pipe_order_interpolation_and_recovery() {
    let src = r#"
fn apply(f: fn(Int) -> Int) { f(7) }
fn capture(n: Int) { apply(|x| (x - n) * 5) }
fn closure(v: Int) { apply(|k| (k - v) * 5) }
fn changed(v: Int) { apply(|k| (v - k) * 5) }
fn scale(x: Int, y: Int) { x * y }
fn send(n: Int) { (n + 1) |> scale(3) |> scale(4) }
fn repeat(m: Int) { (m + 1) |> scale(3) |> scale(4) }
fn reorder(n: Int) { (n + 1) |> scale(4) |> scale(3) }
fn label(n: Int) { "total #{(n + 1) * 3 - 4}." }
fn name(k: Int) { "total #{(k + 1) * 3 - 4}." }
fn suffix(k: Int) { "total #{(k + 1) * 3 - 4}!" }
error Bad(value: Int)
fn read(n: Int) -> Int fails Bad { if n > 3 { n } else { fail Bad(n) } }
fn recover(v: Int) { read(v) escape { Bad(k) -> k - 1 } }
fn fallback(x: Int) { read(x) escape { Bad(n) -> n - 1 } }
fn changed_handler(v: Int) { read(v) escape { Bad(k) -> v - 1 } }
"#;
    assert_duplicates(src, &["closure", "repeat", "name", "fallback"]);
}

#[test]
fn a_matching_test_helper_may_be_an_independent_oracle() {
    let temp = project(&[
        (
            "src/lib.emel",
            "pub fn price(x: Int) -> Int { (x + 1) * 2 - 7 }",
        ),
        (
            "test/checks.emel",
            "fn expected(n: Int) { (n + 1) * 2 - 7 }",
        ),
    ]);
    let report = path(temp.path(), &["--only", "EL103"], 0);
    assert_eq!(ids(&report), ["EL103"]);
    let finding = &report["diagnostics"][0];
    assert!(finding["hint"].as_str().unwrap().contains("independent"));
    assert_eq!(finding["location"]["path"], "test/checks.emel");
    assert_eq!(finding["related"][0]["location"]["path"], "src/lib.emel");
}

#[test]
fn forwarding_preserves_effects_and_errors_and_excludes_cycles() {
    let report = stdin(
        r#"
effect Trace {
  fn record() -> ()
}
error Bad
fn one(n: Int) -> Int { n + 1 }
fn widened(n: Int) -> Int uses { Trace } { one(n) }
fn can_fail(n: Int) -> Int fails Bad { one(n) }
fn plain(n: Int) -> Int { n |> one }
fn a(n: Int) -> Int { b(n) }
fn b(n: Int) -> Int { a(n) }
"#,
        &["--only", "EL104"],
        0,
    );
    assert_eq!(ids(&report), ["EL104"]);
    assert_eq!(location(&report, 0)["start"]["line"], 9);
}

#[test]
fn local_names_can_change_but_argument_slots_and_evaluation_order_matter() {
    let source = r#"
fn first(n: Int) {
  fn apply(x: Int, y: Int) { (x - y) * 7 + n }
  apply(x: n, y: 3)
}
fn twin(m: Int) {
  fn calculate(a: Int, b: Int) { (a - b) * 7 + m }
  calculate(a: m, b: 3)
}
fn swapped(m: Int) {
  fn calculate(a: Int, b: Int) { (a - b) * 7 + m }
  calculate(b: m, a: 3)
}
fn pass(n: Int) {
  fn apply(x: Int, y: Int) { (x - y) * 7 + n }
  apply(y: 3, x: n)
}
"#;
    assert_duplicates(source, &["twin"]);
}
