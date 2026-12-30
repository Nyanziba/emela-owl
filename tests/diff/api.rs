//! Two valid Pomes can hide a breaking change when their clients are edited
//! in the same commit. Check both the change and the historical evidence.
use super::*;

const API: &str = include_str!("../../cases/integration/api/base/src/api.emel");
const CLIENT: &str = include_str!("../../cases/integration/api/base/src/lib.emel");
const CHANGED_API: &str = include_str!("../../cases/integration/api/changed/src/api.emel");
const CHANGED_CLIENT: &str = include_str!("../../cases/integration/api/changed/src/lib.emel");
const KEPT_API: &str = include_str!("../../cases/integration/api/kept/src/api.emel");
const KEPT_CLIENT: &str = include_str!("../../cases/integration/api/kept/src/lib.emel");
const ONLY: &[&str] = &["--only", "EL507,EL516,EL517,EL518"];

fn updated(old: (&str, &str), new: (&str, &str)) -> TempDir {
    let temp = repo(&[("src/api.emel", old.0), ("src/lib.emel", old.1)]);
    fs::write(temp.path().join("src/api.emel"), new.0).unwrap();
    fs::write(temp.path().join("src/lib.emel"), new.1).unwrap();
    temp
}

fn example() -> TempDir {
    updated((API, CLIENT), (CHANGED_API, CHANGED_CLIENT))
}

fn message(r: &Value, id: &str) -> String {
    r["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["id"] == id)
        .map(|d| d["message"].as_str().unwrap())
        .collect::<Vec<_>>()
        .join("\n")
}

fn replay(api: &str, client: &str, new_api: &str, new_client: &str) -> Value {
    let t = updated((api, client), (new_api, new_client));
    lint(t.path(), &["--only", "EL518"], 0)
}

#[test]
fn coordinated_migration_checks_the_old_label_without_writes_or_source_leaks() {
    let t = example();
    let root = t.path();
    let before = snapshots(root);
    let r = lint(root, ONLY, 0);
    assert_eq!(ids(&r), ["EL516", "EL517", "EL518"]);
    assert!(message(&r, "EL516").contains("private"));
    assert!(message(&r, "EL517").contains("'grams'"));
    assert!(message(&r, "EL518").contains("E3103"));
    assert_eq!(r["api_replay"]["candidates"], 1);
    assert_eq!(r["api_replay"]["replayed"], 1);
    assert_eq!(r["api_replay"]["failed"], 1);
    assert_eq!(r["api_replay"]["unassessed"], 0);
    let d = &r["diagnostics"][2];
    assert_eq!(d["location"]["path"], "src/api.emel");
    assert_eq!(d["location"]["start"]["line"], 4);
    assert_eq!(d["related"][0]["role"], "baseline_definition");
    assert_eq!(d["related"][0]["location"]["start"]["line"], 3);
    assert_eq!(d["related"][1]["role"], "baseline_reference");
    assert_eq!(d["related"][1]["location"]["path"], "src/lib.emel");
    assert_eq!(d["related"][1]["location"]["start"]["column"], 23);
    assert!(!r.to_string().contains("grams: 6"));
    let denied = lint(root, &["--only", "EL518", "--deny-review"], 1);
    assert_eq!(ids(&denied), ["EL518"]);
    assert_eq!(denied["summary"]["blocking"], 1);
    assert_eq!(before, snapshots(root));
    let kept = updated((API, CLIENT), (KEPT_API, KEPT_CLIENT));
    let r = lint(kept.path(), ONLY, 0);
    assert!(ids(&r).is_empty());
    assert_eq!(r["api_replay"]["candidates"], 0);
}

#[test]
fn broad_fallback_is_suppressed_only_when_the_specific_warning_is_visible() {
    let t = example();
    let r = lint(t.path(), &["--only", "EL507"], 0);
    assert_eq!(ids(&r), ["EL507", "EL507"]);
    assert!(r.get("api_replay").is_none());
    let r = lint(t.path(), &["--ignore", "EL517"], 0);
    assert_eq!(ids(&r), ["EL516", "EL507", "EL518"]);
    assert_eq!(r["ignored"]["EL517"], 1);
    let r = lint(t.path(), &["--ignore", "EL516"], 0);
    assert_eq!(ids(&r), ["EL507", "EL517", "EL518"]);
    assert_eq!(r["ignored"]["EL516"], 1);
}

#[test]
fn nested_client_errors_belong_to_the_innermost_resolved_definition() {
    let r = replay(
        "pub fn mk(n: Int) { n + 1 }\npub fn price(n: Int) { n * 2 }",
        "import Api\npub fn fee(n: Int) -> Int { Api.price(Api.mk(n)) }",
        "pub fn mk(n: Int) { n > 0 }\npub fn price(grams: Int) { grams * 2 }",
        "import Api\npub fn fee(n: Int) -> Int { if Api.mk(n) { Api.price(n) } else { 0 } }",
    );
    assert_eq!(ids(&r), ["EL518"]);
    let m = message(&r, "EL518");
    assert!(m.contains("Api.mk") && m.contains("E3001") && !m.contains("Api.price"));
}

#[test]
fn function_values_and_named_constructors_have_evidence_even_without_an_ordinary_call() {
    for (old, client, new, new_client, code) in [
        (
            "pub fn mk(n: Int) { n + 1 }",
            "import Api\nfn apply(f: fn(Int) -> Int) -> Int { f(6) }\npub fn fee() -> Int { apply(Api.mk) }",
            "pub fn mk(n: Int) { n > 0 }",
            "pub fn fee() -> Int { 0 }",
            "E3001",
        ),
        (
            "pub type Weight(grams: Int)",
            "import Api\npub fn fee(n: Int) -> Api.Weight { Api.Weight(grams: n) }",
            "pub type Weight(value: Int)",
            "import Api\npub fn fee(n: Int) -> Api.Weight { Api.Weight(value: n) }",
            "E3103",
        ),
        (
            "pub type Weight(grams: Int)",
            "import Api\npub fn fee(x: Api.Weight) -> Int { x.grams }",
            "pub type Weight(value: Int)",
            "import Api\npub fn fee(x: Api.Weight) -> Int { x.value }",
            "E3106",
        ),
        (
            "pub type Weight(grams: Int)",
            "import Api\npub fn fee(x: Api.Weight) -> Int { 0 }",
            "pub type New(grams: Int)",
            "import Api\npub fn fee(x: Api.New) -> Int { 0 }",
            "E2102",
        ),
    ] {
        let r = replay(old, client, new, new_client);
        assert_eq!(ids(&r), ["EL518"], "{r}");
        assert!(message(&r, "EL518").contains(code), "{r}");
    }
}

#[test]
fn exhaustive_matches_and_removed_patterns_are_compiler_backed() {
    let old = "pub enum State { New, Done }";
    let client =
        "import Api\npub fn fee(x: Api.State) -> Int { x match { Api.New -> 0\n Api.Done -> 1 } }";
    let now = client.replace("Api.Done", "_");
    for (changed, code) in [
        ("pub enum State { New, Done, Old }", "E3102"),
        ("pub enum State { New, End }", "E2102"),
    ] {
        let r = replay(old, client, changed, &now);
        assert_eq!(ids(&r), ["EL518"]);
        assert!(message(&r, "EL518").contains(code), "{r}");
        assert!(message(&r, "EL518").contains("Api.State"));
    }
}

#[test]
fn missing_module_can_break_even_an_import_without_calls() {
    let t = repo(&[
        ("src/api.emel", API),
        ("src/lib.emel", "import Api\npub fn fee() { 1 }"),
    ]);
    fs::remove_file(t.path().join("src/api.emel")).unwrap();
    fs::write(t.path().join("src/lib.emel"), "pub fn fee() { 1 }").unwrap();
    let r = lint(t.path(), &["--only", "EL518"], 0);
    assert_eq!(ids(&r), ["EL518"]);
    assert!(message(&r, "EL518").contains("module Api"));
    assert!(message(&r, "EL518").contains("E2004"));
    assert!(location(&r, 0).is_null());
    assert_eq!(
        r["diagnostics"][0]["related"][1]["location"]["start"]["line"],
        1
    );
}

#[test]
fn unchanged_positional_call_and_unrelated_same_named_api_are_clean() {
    let client = "import Api\npub fn fee() -> Int { Api.quote(6) }";
    let t = repo(&[
        ("src/api.emel", API),
        ("src/lib.emel", client),
        ("src/other.emel", API),
        (
            "src/consumer.emel",
            "import Other\npub fn fee() -> Int { Other.quote(grams: 6) }",
        ),
    ]);
    fs::write(t.path().join("src/api.emel"), CHANGED_API).unwrap();
    fs::write(
        t.path().join("src/consumer.emel"),
        "pub fn fee() -> Int { 6 }",
    )
    .unwrap();
    let r = lint(t.path(), &["--only", "EL518", "--deny-review"], 0);
    assert!(ids(&r).is_empty());
    assert_eq!(r["api_replay"]["unchanged"], 1);
    assert_eq!(r["api_replay"]["candidates"], 1);
    assert_eq!(r["api_replay"]["replayed"], 0);
    let r = replay(
        API,
        client,
        CHANGED_API,
        &format!("# file moved down\n{client}"),
    );
    assert!(ids(&r).is_empty());
    assert_eq!(r["api_replay"]["replayed"], 1);
    assert_eq!(r["api_replay"]["unassessed"], 0);
}

#[test]
fn other_errors_in_old_clients_are_not_attributed_to_the_changed_call() {
    let t = repo(&[
        ("src/api.emel", API),
        ("src/other.emel", "fn helper() { 1 }"),
        (
            "src/lib.emel",
            "import Api\nimport Other\npub fn fee() -> Int { Api.quote(6) }",
        ),
    ]);
    fs::write(t.path().join("src/api.emel"), CHANGED_API).unwrap();
    fs::remove_file(t.path().join("src/other.emel")).unwrap();
    fs::write(t.path().join("src/lib.emel"), CHANGED_CLIENT).unwrap();
    let r = lint(t.path(), &["--only", "EL518", "--deny-review"], 0);
    assert!(ids(&r).is_empty(), "{r}");
    assert_eq!(r["api_replay"]["details"]["src/lib.emel"], "other_errors");
    assert_eq!(r["skipped"]["EL518"], 1);
    assert_eq!(r["api_replay"]["failed"], 0);
}

#[test]
fn deleted_or_moved_clients_are_unassessed_in_text_json_and_sarif() {
    let t = repo(&[
        ("src/api.emel", API),
        ("src/old.emel", CLIENT),
        ("src/lib.emel", CLIENT),
    ]);
    let p = t.path();
    fs::write(p.join("src/api.emel"), CHANGED_API).unwrap();
    fs::remove_file(p.join("src/old.emel")).unwrap();
    fs::rename(p.join("src/lib.emel"), p.join("src/moved.emel")).unwrap();
    fs::write(p.join("src/moved.emel"), CHANGED_CLIENT).unwrap();
    let args = ["--only", "EL518", "--deny-review"];
    let r = lint(p, &args, 0);
    assert!(ids(&r).is_empty());
    assert_eq!(r["api_replay"]["unassessed"], 2);
    assert_eq!(
        r["api_replay"]["details"]["src/lib.emel"],
        "moved_or_deleted"
    );
    let output = cmd()
        .arg(p)
        .args(["--diff", "HEAD", "--sarif"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success());
    let sarif: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(sarif["runs"][0]["properties"]["apiReplay"], r["api_replay"]);
    let output = cmd()
        .arg(p)
        .args(["--diff", "HEAD"])
        .args(args)
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("2 unassessed") && text.contains("src/old.emel — moved_or_deleted"));
}

#[test]
fn replay_budget_uses_deterministic_file_order_and_does_not_reuse_overlays() {
    let t = project(&[("src/api.emel", API)]);
    let root = t.path();
    let names: Vec<_> = (0..10)
        .map(|i| root.join(format!("src/shop{i}.emel")))
        .collect();
    for path in &names {
        fs::write(path, CLIENT).unwrap();
    }
    git(root, &["init", "-q", "-b", "main"]);
    commit(root);
    for path in &names {
        fs::write(path, CHANGED_CLIENT).unwrap();
    }
    fs::write(root.join("src/api.emel"), CHANGED_API).unwrap();
    let r = lint(root, &["--only", "EL518", "--limit", "1"], 0);
    assert_eq!(r["api_replay"]["candidates"], 10);
    assert_eq!(r["api_replay"]["replayed"], 8);
    assert_eq!(r["api_replay"]["failed"], 8);
    assert_eq!(r["api_replay"]["unassessed"], 2);
    assert_eq!(
        r["api_replay"]["details"]["src/shop8.emel"],
        "budget_exhausted"
    );
    assert_eq!(r["summary"]["omitted"], 7);
    assert_eq!(r["skipped"]["EL518"], 2);
}

#[test]
fn no_new_api_warning_for_private_test_only_or_generalized_declarations() {
    let t = repo(&[
        (
            "src/lib.emel",
            "pub fn echo(n: Int) -> Int { n }\nfn helper() { 1 }",
        ),
        ("test/fixture.emel", "pub fn test_only() -> Int { 3 }"),
    ]);
    fs::write(
        t.path().join("src/lib.emel"),
        "pub fn echo[A](n: A) -> A { n }\nfn helper() { True }",
    )
    .unwrap();
    fs::write(
        t.path().join("test/fixture.emel"),
        "pub fn another() -> Int { 3 }",
    )
    .unwrap();
    let r = lint(t.path(), ONLY, 0);
    assert_eq!(ids(&r), ["EL507"]);
    assert_eq!(location(&r, 0)["path"], "src/lib.emel");
    assert_eq!(r["api_replay"]["candidates"], 0);
}

#[test]
fn declared_and_inferred_contracts_report_specific_directional_changes() {
    for (before, after, id, reason) in [
        (
            "pub type Weight(grams: Int) derive Eq",
            "pub opaque type Weight(grams: Int) derive Eq",
            "EL516",
            "opaque",
        ),
        (
            "pub type Weight(grams: Int) derive Eq",
            "pub type Weight(grams: Int)",
            "EL516",
            "provides Eq",
        ),
        (
            "pub type Weight(grams: Int)",
            "pub type Weight(weight: Int)",
            "EL516",
            "field 'grams'",
        ),
        (
            "pub enum State { New, Done }",
            "pub enum State { New }",
            "EL516",
            "constructor Done",
        ),
        (
            "pub enum State { New }",
            "pub enum State { New, Done }",
            "EL517",
            "exhaustive",
        ),
        (
            "pub type Weight(n: Int)",
            "pub type Weight(n: Int, tax: Int)",
            "EL517",
            "arity",
        ),
        (
            "pub trait Scale { fn mass(self) -> Int }",
            "pub trait Scale { fn mass(self) -> Int\nfn id(self) -> Int }",
            "EL517",
            "required trait function id",
        ),
        (
            "pub effect Meter { fn read() -> Int }",
            "pub effect Meter { fn read() -> Int\nfn put(n: Int) -> Int }",
            "EL517",
            "required effect operation put",
        ),
        (
            "pub fn echo[A](n: A) -> A { n }",
            "pub fn echo[A: Eq](n: A) -> A { n }",
            "EL517",
            "requires Eq",
        ),
        (
            "pub fn pick(n: Int) { 7 }",
            "pub fn pick(n: Bool) { 7 }",
            "EL517",
            "argument 1 changed from Int to Bool",
        ),
        (
            "pub fn price() { 7 }",
            "pub fn price() { True }",
            "EL517",
            "result type changed from Int to Bool",
        ),
        (
            "pub effect Gauge { fn read() -> Int }\npub fn cost() { 1 }",
            "pub effect Gauge { fn read() -> Int }\npub fn cost() {\n g <- Gauge\n g.read()\n}",
            "EL517",
            "requires effect Gauge",
        ),
        (
            "pub error Invalid\npub fn cost(n: Int) { n }",
            "pub error Invalid\npub fn cost(n: Int) { if n < 0 { fail Invalid }\nn }",
            "EL517",
            "fail with Invalid",
        ),
    ] {
        let t = repo(&[("src/lib.emel", before)]);
        fs::write(t.path().join("src/lib.emel"), after).unwrap();
        let r = lint(t.path(), ONLY, 0);
        assert_eq!(ids(&r), [id], "{reason} {r}");
        assert!(message(&r, id).contains(reason), "{reason} {r}");
    }
}

#[test]
fn callbacks_and_returned_effects_have_opposite_variance() {
    let accepts = "pub effect Gauge { fn read() -> Int }\npub fn inspect(f: fn() -> Int fails {} uses { Gauge }) -> Int { 1 }";
    let narrow = accepts.replace("{ Gauge }", "{}");
    let r = changes(accepts, &narrow);
    assert!(
        message(&r, "EL517").contains("callback with effect Gauge"),
        "{r}"
    );
    let r = changes(&narrow, accepts);
    assert_eq!(ids(&r), ["EL507"]);
    let reads = "pub effect Gauge { fn read() -> Int }\npub fn cost() {\n g <- Gauge\n g.read()\n}";
    let r = changes(
        reads,
        "pub effect Gauge { fn read() -> Int }\npub fn cost() { 1 }",
    );
    assert_eq!(ids(&r), ["EL507"]);
    let r = changes(
        "pub fn echo[A: Eq](n: A) -> A { n }",
        "pub fn echo[A](n: A) -> A { n }",
    );
    assert_eq!(ids(&r), ["EL507"]);
}

#[test]
fn incomplete_programs_never_produce_client_verdicts() {
    let t = repo(&[("src/api.emel", API), ("src/lib.emel", CLIENT)]);
    fs::write(t.path().join("src/api.emel"), CHANGED_API).unwrap();
    let r = lint(t.path(), ONLY, 2);
    assert!(ids(&r).contains(&"E3103"));
    assert!(r.get("api_replay").is_none());
    assert!(!ids(&r).iter().any(|id| id.starts_with("EL51")));
}
