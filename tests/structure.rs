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
fn unsupported() { takes_lambda(|x| x + 3) }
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
