//! Local, disposable histories. No checkout or remote is needed by the tool.
#[path = "diff/api.rs"]
mod api;
mod common;
use common::*;
use serde_json::Value;
use std::{collections::BTreeSet, fs, path::Path, process::Command};
use tempfile::TempDir;

fn git(root: &Path, args: &[&str]) -> String {
    let mut cmd = Command::new("git");
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("GIT_") {
            cmd.env_remove(k);
        }
    }
    let output = cmd
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "user.name=Linter test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgSign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn commit(root: &Path) -> String {
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "fixture"]);
    git(root, &["rev-parse", "HEAD"])
}

fn repo(files: &[(&str, &str)]) -> TempDir {
    let temp = project(files);
    git(temp.path(), &["init", "-q", "-b", "main"]);
    commit(temp.path());
    temp
}

fn lint(root: &Path, flags: &[&str], code: i32) -> Value {
    path(root, &[&["--diff", "HEAD"][..], flags].concat(), code)
}

const BASE: &str = include_str!("../cases/review/diff/base/src/lib.emel");
const CHANGED: &str = include_str!("../cases/review/diff/changed/src/lib.emel");
const ADDED: &str = include_str!("../cases/review/diff/changed/src/unused.emel");
const KEPT: &str = include_str!("../cases/review/diff/kept/src/lib.emel");

#[test]
fn git_findings_selection_locations_and_no_writes() {
    let temp = repo(&[("src/lib.emel", BASE)]);
    let root = temp.path();
    fs::write(root.join("src/lib.emel"), CHANGED).unwrap();
    fs::write(root.join("src/unused.emel"), ADDED).unwrap();
    let head = git(root, &["rev-parse", "HEAD"]);
    let before = snapshots(root);
    let full = lint(root, &["--review", "--complexity"], 0);
    assert_eq!(full["active_rules"].as_array().unwrap().len(), 102);
    assert_eq!(full["baseline"]["commit"], head);
    assert_eq!(full["baseline"]["reference"], "HEAD");
    assert_eq!(full["baseline"]["external_dependencies"], false);
    assert_eq!(full["summary"]["review"], 7, "{:?}", ids(&full));
    assert_eq!(full["summary"]["blocking"], 0);
    let mut matched = BTreeSet::new();
    for d in full["diagnostics"].as_array().unwrap() {
        let id = d["id"].as_str().unwrap();
        let at = &d["location"];
        let source = match at["path"].as_str().unwrap() {
            "src/lib.emel" => CHANGED,
            "src/unused.emel" => ADDED,
            p => panic!("unexpected file {p}"),
        };
        let line = source
            .lines()
            .nth(at["start"]["line"].as_u64().unwrap() as usize - 1)
            .unwrap();
        assert!(line.ends_with(&format!("# expect {id}")), "{d}");
        assert_eq!(d["blocking"], false);
        assert_eq!(d["level"], "review");
        if id != "EL505" {
            assert!(
                d["related"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|r| r["role"].as_str().unwrap().starts_with("baseline_"))
            );
        }
        if id == "EL504" {
            assert_eq!(d["related"][1]["role"], "changed_implementation");
        }
        matched.insert(id);
    }
    let catalogue: Value = serde_json::from_slice(
        &cmd()
            .args(["--list-rules", "--json"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let diff_rules = catalogue["rules"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["requires_diff"] == true && r["id"].as_str().unwrap() <= "EL507")
        .map(|r| r["id"].as_str().unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(matched, diff_rules);
    assert_eq!(lint(root, &[], 0)["diagnostics"], full["diagnostics"]);
    let denied = lint(root, &["--deny-review", "--limit", "2"], 1);
    assert_eq!(denied["summary"]["blocking"], 7);
    assert_eq!(denied["summary"]["omitted"], 5);
    let focused = lint(root, &["--only", "EL501,EL504"], 0);
    assert_eq!(ids(&focused), ["EL501", "EL504"]);
    let ignored = lint(root, &["--ignore", "EL502"], 0);
    assert_eq!(ignored["ignored"]["EL502"], 1);
    assert_eq!(ignored["summary"]["total"], 6);
    assert_eq!(before, snapshots(root));
}

#[test]
fn no_false_positives_for_new_inputs_explicit_recovery_and_extracted_checks() {
    let temp = repo(&[("src/lib.emel", BASE)]);
    fs::write(temp.path().join("src/lib.emel"), KEPT.replace('\n', "\r\n")).unwrap();
    let report = lint(temp.path(), &["--deny-review"], 0);
    assert!(ids(&report).is_empty());
    for id in 501..=507 {
        assert!(KEPT.contains(&format!("# keep EL{id}")));
    }
}

#[test]
fn actual_fork_point_packed_refs_and_worktree_with_spaces() {
    let temp = repo(&[("src/lib.emel", BASE)]);
    let root = temp.path();
    let fork = git(root, &["rev-parse", "HEAD"]);
    let dir = tempfile::tempdir().unwrap();
    let checkout = dir.path().join("a working tree");
    git(
        root,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "topic",
            checkout.to_str().unwrap(),
        ],
    );
    fs::write(
        root.join("src/extra.emel"),
        "pub fn another(n: Int) { n + 2 }",
    )
    .unwrap();
    commit(root);
    fs::write(checkout.join("src/lib.emel"), KEPT).unwrap();
    commit(&checkout);
    git(root, &["pack-refs", "--all"]);
    git(root, &["repack", "-ad"]);
    let before = snapshots(root);
    let result = json(
        cmd()
            .env("GIT_DIR", root.join("wrong"))
            .env("GIT_WORK_TREE", root)
            .args(["--json", "--diff", "main", "--deny-review"])
            .arg(checkout.join("src"))
            .output()
            .unwrap(),
        0,
    );
    assert_eq!(result["baseline"]["commit"], fork);
    assert!(ids(&result).is_empty());
    assert_eq!(before, snapshots(root));
}

#[test]
fn missing_history_and_broken_baseline_preserve_current_findings() {
    let temp = repo(&[("src/lib.emel", "fn broken() { does_not_exist() }")]);
    let root = temp.path();
    fs::write(root.join("src/lib.emel"), "fn work() -> Int { todo() }").unwrap();
    let result = lint(root, &[], 2);
    assert!(ids(&result).contains(&"EL001"));
    assert_eq!(result["summary"]["errors"], 1);
    let error = &result["diagnostics"][0];
    assert_eq!(error["source"], "emela");
    assert!(error["location"].is_null());
    assert!(error["message"].as_str().unwrap().starts_with("Baseline:"));
    assert!(
        error["related"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["role"] == "baseline_error")
    );
    for reference in [
        "unavailable",
        ":/pattern",
        "HEAD:some/file",
        "-bad-option",
        "",
    ] {
        let r = path(root, &[&format!("--diff={reference}")], 2);
        assert_eq!(ids(&r), ["GIT001", "EL001"]);
    }
}

#[test]
fn deleted_file_has_no_invented_current_position() {
    let temp = repo(&[
        ("src/lib.emel", BASE),
        (
            "src/other.emel",
            "pub fn compute(n: Int) { n + 7 }\n@test\nfn checks() { assert compute(1) == 8 }",
        ),
    ]);
    fs::remove_file(temp.path().join("src/other.emel")).unwrap();
    let r = lint(temp.path(), &[], 0);
    assert_eq!(ids(&r), ["EL502", "EL516"]);
    for d in r["diagnostics"].as_array().unwrap() {
        assert!(d["location"].is_null());
        assert_eq!(d["related"][0]["role"], "baseline_definition");
        assert_eq!(d["related"][0]["location"]["path"], "src/other.emel");
    }
}
fn changes(before: &str, after: &str) -> Value {
    let temp = repo(&[("src/lib.emel", before)]);
    fs::write(temp.path().join("src/lib.emel"), after).unwrap();
    lint(temp.path(), &[], 0)
}

#[test]
fn comparing_typed_signatures_ignores_inference_and_type_parameter_spelling() {
    let before = r#"
pub type Boxed[A](item: A)
pub enum Status { Pending, Done }
pub fn wrap[A](n: A) { Boxed(item: n) }
pub fn number() { 2 }
pub fn label(n: Int) -> Int { n * 4 }
pub fn hidden(n: Int) -> Bool { n > 3 }
"#;
    let after = r#"
fn unrelated() { 7 }
pub type Boxed[T](item: T)
pub enum Status { Pending, Done, Failed }
pub fn wrap[B](n: B) -> Boxed[B] { Boxed(item: n) }
pub fn number() { "two" }
pub fn label(value: Int) -> Int { value * 4 }
fn hidden(n: Int) -> Bool { n > 3 }
"#;
    let r = changes(before, after);
    let lines: Vec<_> = r["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["id"] == "EL516" || d["id"] == "EL517")
        .map(|d| d["location"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(lines, [4, 6, 7, 8]);
}

#[test]
fn comparisons_match_inputs_in_parameter_order_and_do_not_leak_values() {
    let old = r#"
pub fn sum(a: Int, b: Int) { a + b }
pub fn find(n: Int) { Some(n) }
pub fn result(n: Int) -> String { if n == 4 { "secret" } else { "" } }
@test
fn multiple() {
  assert sum(1, 2) == 3
  assert sum(1, 2) == 3
  assert sum(4, 5) == 9
  assert find(1) == Some(1)
  assert result(4) == "old secret"
  assert sum(3, 7) == 10
}
"#;
    let new = r#"
pub fn sum(a: Int, b: Int) { a + b }
pub fn find(n: Int) { Some(n) }
pub fn result(n: Int) -> String { if n == 4 { "secret" } else { "" } }
@test
fn multiple() {
  assert 9 == sum(4, 5)
  assert sum(1, 2) == 3
  assert sum(b: 2, a: 1) == 4
  assert find(1).is_some()
  x = result(4)
  assert x == "new secret"
  if sum(2, 3) > 0 { assert sum(3, 7) == 10 }
}
"#;
    let r = changes(old, new);
    assert_eq!(ids(&r), ["EL504", "EL501", "EL504", "EL501"]);
    assert!(!r.to_string().contains("secret"));
}

#[test]
fn regrouped_or_renamed_checks_and_reordered_declarations_are_not_deletions() {
    let before = "
pub fn score(n: Int) { n + 2 }
@test
fn a() { assert score(0) == 2 }
@test
fn b() { assert score(1) == 3 }
@test
fn c() {
  assert score(2) == 4
  assert score(3) == 5
}
@test
fn before() { assert score(4) == 6 }
";
    let after = "
@test
fn after() { assert score(4) == 6 }
@test
fn d() { assert score(3) == 5 }
@test
fn c() { assert score(2) == 4 }
@test
fn a() {
  assert score(0) == 2
  assert score(1) == 3
}
pub fn score(n: Int) -> Int { n + 2 }
";
    assert!(ids(&changes(before, after)).is_empty());
    let dropped = changes(before, &before.replace("@test\nfn b()", "fn b()"));
    assert_eq!(ids(&dropped), ["EL502"]);
}

#[test]
fn reachable_callbacks_and_test_helpers_are_distinct_from_dead_cycles() {
    let old = "pub fn value() { 3 }";
    let new = "pub fn value() { increment(2) }
fn increment(n: Int) { n + 1 }
fn square(n: Int) { n * n }
pub fn squares(xs: List[Int]) { xs.map(square) }
fn check() { assert value() == 3 }
@test
fn example() { check() }
fn left(n: Int) -> Int { right(n - 1) }
fn right(n: Int) -> Int { if n <= 0 { 0 } else { left(n) } }
effect Meter { fn read() -> Int }
fn initial() { 20 }
handler Data: Meter { fn read() { initial() } }
";
    let r = changes(old, new);
    assert_eq!(ids(&r), ["EL505", "EL505"]);
    assert_eq!(location(&r, 0)["start"]["line"], 8);
    assert_eq!(location(&r, 1)["start"]["line"], 9);
}

#[test]
fn comparison_does_not_require_a_pome_for_a_standalone_file() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let file = root.join("standalone.emel");
    fs::write(&file, "pub fn read() { 1 }").unwrap();
    git(root, &["init", "-q", "-b", "main"]);
    commit(root);
    fs::write(&file, "pub fn read() { False }").unwrap();
    let r = lint(&file, &[], 0);
    assert_eq!(ids(&r), ["EL517"]);
    assert_eq!(r["baseline"]["external_dependencies"], false);
    fs::write(root.join("Pome.toml"), "").unwrap();
    fs::create_dir(root.join("src")).unwrap();
    fs::rename(&file, root.join("src/lib.emel")).unwrap();
    assert_eq!(ids(&lint(root, &[], 2)), ["GIT002"]);
}

const DEP: &str = r#"
[pome]
name = "github.com/example/tools"
module = "Tools"
emela = "0.29.2"
version = "0.1.0"
"#;

const APP: &str = r#"
[pome]
name = "github.com/example/app"
version = "0.1.0"
emela = "0.29.2"
[dependencies]
"github.com/example/tools" = "v0.1.0"
[replace]
"github.com/example/tools" = { path = "../dep" }
"#;

#[test]
fn tracked_replacements_use_the_base_version_and_external_ones_are_disclosed() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let app = root.join("app");
    fs::create_dir_all(app.join("src")).unwrap();
    fs::create_dir_all(root.join("dep/src")).unwrap();
    fs::write(app.join("Pome.toml"), APP).unwrap();
    fs::write(app.join("Pome.lock"), "version = 1\n").unwrap();
    fs::write(
        app.join("src/lib.emel"),
        "import Tools\npub fn work() { Tools.read() }",
    )
    .unwrap();
    fs::write(root.join("dep/Pome.toml"), DEP).unwrap();
    let dep = root.join("dep/src/lib.emel");
    fs::write(&dep, "pub fn read() { 1 }").unwrap();
    git(root, &["init", "-q", "-b", "main"]);
    commit(root);
    fs::write(&dep, "pub fn read() { True }").unwrap();
    let r = lint(&app, &[], 0);
    assert_eq!(ids(&r), ["EL517"]);
    assert_eq!(r["baseline"]["external_dependencies"], false);
    git(&app, &["init", "-q", "-b", "main"]);
    commit(&app);
    let r = lint(&app, &[], 0);
    assert!(ids(&r).is_empty());
    assert_eq!(r["baseline"]["external_dependencies"], true);
}

#[test]
fn baseline_never_substitutes_a_current_dependency_or_lfs_content() {
    let temp = repo(&[
        ("Pome.toml", &APP.replace("../dep", "dep")),
        ("Pome.lock", "version = 1\n"),
        (
            "src/lib.emel",
            "import Tools\npub fn work() { Tools.read() }",
        ),
    ]);
    let root = temp.path();
    fs::create_dir_all(root.join("dep/src")).unwrap();
    fs::write(root.join("dep/Pome.toml"), DEP).unwrap();
    fs::write(root.join("dep/src/lib.emel"), "pub fn read() { 1 }").unwrap();
    assert_eq!(lint(root, &[], 2)["summary"]["errors"], 1);
    fs::write(
        root.join("src/lib.emel"),
        "version https://git-lfs.github.com/spec/v1\noid sha256:abc\nsize 10\n",
    )
    .unwrap();
    commit(root);
    fs::write(root.join("src/lib.emel"), "fn current() { 1 }").unwrap();
    let r = lint(root, &[], 2);
    assert!(
        r["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("Baseline:")
    );
}

#[test]
fn directly_called_helpers_and_integer_intervals_use_semantic_bounds() {
    let before = r#"
fn read(n: Int) { n + 1 }
fn rate(n: Float) { n / 2.0 }
fn verify() {
  assert read(1) > 1
  assert read(2) >= 3
  assert read(3) <= 4
  assert rate(4.0) == 2.0
  assert rate(6.0) == -3.0
}
@test
fn run() { verify() }
"#;
    let after = before
        .replace("(1) > 1", "(1) >= 2")
        .replace("(2) >= 3", "(2) >= 1")
        .replace("(3) <= 4", "(3) < 4")
        .replace("== 2.0", "== 2.00")
        .replace("== -3.0", "== 3.0");
    let r = changes(before, &after);
    assert_eq!(ids(&r), ["EL501", "EL504"]);
    assert_eq!(location(&r, 0)["start"]["line"], 6);
    assert_eq!(location(&r, 1)["start"]["line"], 9);
}

#[test]
fn effect_sets_use_names_and_changed_signatures_include_new_errors() {
    let before = r#"
pub error NotFound
pub error Invalid
pub fn read(n: Int) -> Int fails Invalid | NotFound {
  if n == 0 { fail NotFound }
  if n < 0 { fail Invalid }
  n
}
pub fn score(n: Int) { n * 3 }
"#;
    let after = before
        .replace("fails Invalid | NotFound", "fails NotFound | Invalid")
        .replace(
            "fn score(n: Int) { n * 3 }",
            "fn score(n: Int) -> Int fails Invalid { if n < 0 { fail Invalid }\n n * 3 }",
        );
    let r = changes(before, &after);
    assert_eq!(ids(&r), ["EL512", "EL517"]);
    assert_eq!(location(&r, 0)["start"]["line"], 9);
}

#[test]
fn new_and_renamed_tests_can_delegate_to_the_original_check() {
    let before = "fn cost(n: Int) { n + 6 }\n@test\nfn check() { assert cost(0) == 6 }";
    let after = "fn cost(n: Int) { n + 6 }\nfn check() { assert cost(0) == 6 }\n@test\nfn prices() { check() }";
    assert!(ids(&changes(before, after)).is_empty());
}

#[cfg(unix)]
#[test]
fn comparison_never_runs_checkout_filters_hooks_or_fsmonitor() {
    use std::os::unix::fs::PermissionsExt;
    let temp = repo(&[
        ("src/lib.emel", BASE),
        (".gitattributes", "*.emel filter=forbidden diff=forbidden"),
    ]);
    let root = temp.path();
    fs::write(root.join("src/lib.emel"), KEPT).unwrap();
    git(root, &["add", "src/lib.emel"]);
    fs::write(root.join("src/lib.emel"), CHANGED).unwrap();
    let hook = root.join(".git/hooks/post-checkout");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    fs::write(&hook, "#!/bin/sh\ntouch should-not-run\nexit 1\n").unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    for key in [
        "core.fsmonitor",
        "filter.forbidden.smudge",
        "filter.forbidden.clean",
        "diff.forbidden.textconv",
        "diff.external",
    ] {
        git(root, &["config", key, hook.to_str().unwrap()]);
    }
    let before = snapshots(root);
    let r = lint(&root.join("src/lib.emel"), &[], 0);
    assert_eq!(r["summary"]["review"], 6);
    assert_eq!(before, snapshots(root));
    assert!(!root.join("should-not-run").exists());
}

#[cfg(unix)]
#[test]
fn historical_source_symlinks_never_follow_current_files() {
    let temp = repo(&[("src/lib.emel", BASE)]);
    let root = temp.path();
    let link = root.join("src/skipped.emel");
    std::os::unix::fs::symlink("../current.emel", &link).unwrap();
    commit(root);
    fs::remove_file(link).unwrap();
    fs::write(root.join("current.emel"), "pub fn newer() { 1 }").unwrap();
    let r = lint(root, &[], 2);
    assert!(
        r["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .starts_with("Baseline:")
    );
}

#[test]
fn gitlink_in_the_source_tree_is_an_incomplete_comparison() {
    let temp = repo(&[("src/lib.emel", BASE)]);
    let root = temp.path();
    let head = git(root, &["rev-parse", "HEAD"]);
    git(
        root,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{head},src/other"),
        ],
    );
    git(root, &["commit", "-qm", "gitlink"]);
    let r = lint(root, &[], 2);
    assert!(
        r["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .starts_with("Baseline:")
    );
}

#[test]
fn suppression_needs_a_new_handler_on_a_fallible_target() {
    let common = r#"
error Missing
fn lookup(n: Int) -> Int fails Missing {
  if n == 0 { fail Missing }
  n
}
pub fn read() { lookup(1) escape { _ -> 0 } }
fn identity(n: Int) { n }
"#;
    let after = common.replace("lookup(1)", "lookup(2)")
        + "\npub fn redundant(n: Int) { identity(n) escape { _ -> 0 } }\n";
    assert!(ids(&changes(common, &after)).is_empty());
    let added = after + "pub fn new_loss(n: Int) { lookup(n) escape { _ -> 0 } }\n";
    assert_eq!(ids(&changes(common, &added)), ["EL503"]);
}

fn load_change(root: &Path, version: &str) {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("cases/advanced/diff")
        .join(version);
    for (p, content) in snapshots(&fixture) {
        let to = root.join(p.strip_prefix(&fixture).unwrap());
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::write(to, content).unwrap();
    }
}

#[test]
fn eight_new_git_comparisons_are_selectable_and_their_counterexamples_are_clean() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path();
    load_change(root, "base");
    git(root, &["init", "-q", "-b", "main"]);
    commit(root);
    let config = root.join("emela-lint.toml");
    let opt = ["--config", config.to_str().unwrap()];
    load_change(root, "changed");
    let before = snapshots(root);
    let expected: BTreeSet<_> = (508..=515).map(|n| format!("EL{n}")).collect();
    let r = lint(root, &opt, 0);
    assert_eq!(
        ids(&r)
            .into_iter()
            .map(str::to_owned)
            .collect::<BTreeSet<_>>(),
        expected
    );
    assert_eq!(r["summary"]["total"], 8);
    for id in expected {
        let d = lint(
            root,
            &[&opt[..], &["--only", &id, "--deny-review"]].concat(),
            1,
        );
        assert_eq!(ids(&d), [id.as_str()]);
        let at = location(&d, 0);
        let file = fs::read_to_string(root.join(at["path"].as_str().unwrap())).unwrap();
        let evidence = at["start"]["line"].as_u64().map_or(file.as_str(), |line| {
            file.lines().nth(line as usize - 1).unwrap()
        });
        assert!(
            evidence.contains(&format!("# expect {id}")),
            "{id}: {evidence}"
        );
    }
    assert_eq!(before, snapshots(root));
    load_change(root, "kept");
    let r = lint(root, &[&opt[..], &["--deny-review"]].concat(), 0);
    assert!(ids(&r).is_empty());
}
#[test]
fn scope_checks_untracked_files_both_ends_of_moves_and_crlf_without_filters() {
    let t = repo(&[
        ("src/lib.emel", "pub fn a() { 1 }"),
        ("notes.txt", "aa\nbb\n"),
        ("old.txt", "text"),
        ("emela-lint.toml", "allowed_paths=['src/']"),
        (".gitattributes", "*.txt filter=bad"),
    ]);
    let root = t.path();
    git(
        root,
        &["config", "filter.bad.clean", "touch should-not-run"],
    );
    fs::write(root.join("notes.txt"), "aa\r\nbb\r\n").unwrap();
    fs::rename(root.join("old.txt"), root.join("new.txt")).unwrap();
    fs::write(root.join("untracked.md"), "note").unwrap();
    let before = snapshots(root);
    let r = lint(
        root,
        &[
            "--only",
            "EL514",
            "--config",
            root.join("emela-lint.toml").to_str().unwrap(),
        ],
        0,
    );
    assert_eq!(ids(&r), ["EL514", "EL514", "EL514"]);
    assert!(location(&r, 0).is_null());
    assert_eq!(
        r["diagnostics"][0]["related"][0]["location"]["path"],
        "old.txt"
    );
    assert_eq!(location(&r, 1)["path"], "new.txt");
    assert_eq!(location(&r, 2)["path"], "untracked.md");
    assert_eq!(snapshots(root), before);
}
#[test]
fn owl_and_legacy_policies_are_both_audited_but_not_implicitly_applied() {
    let t = repo(&[
        ("src/lib.emel", "fn a() { 1 }"),
        ("emela-owl.toml", "max_module_functions=1"),
        ("emela-lint.toml", "max_module_functions=2"),
    ]);
    let root = t.path();
    let new = root.join("emela-owl.toml");
    fs::write(&new, "max_module_functions=5").unwrap();
    fs::remove_file(root.join("emela-lint.toml")).unwrap();
    let both = lint(root, &["--only", "EL515"], 0);
    assert_eq!(ids(&both), ["EL515", "EL515"]);
    let selected = lint(
        root,
        &["--only", "EL515", "--config", new.to_str().unwrap()],
        0,
    );
    assert_eq!(ids(&selected), ["EL515"]);
    assert_eq!(location(&selected, 0)["path"], "emela-owl.toml");
}

#[test]
fn removal_of_policy_is_detected_without_executing_the_previous_settings() {
    let t = repo(&[
        ("src/lib.emel", "fn a() { 1 }"),
        ("emela-lint.toml", "max_module_functions=1"),
    ]);
    fs::remove_file(t.path().join("emela-lint.toml")).unwrap();
    let r = lint(t.path(), &["--only", "EL515"], 0);
    assert_eq!(ids(&r), ["EL515"]);
    assert!(location(&r, 0).is_null());
}

#[test]
fn new_only_compares_static_findings_to_git_but_keeps_change_rules() {
    let temp = repo(&[(
        "src/lib.emel",
        "fn old(){ todo() }\npub fn lost(n: Int) { n + 3 }",
    )]);
    let root = temp.path();
    let old = "# header\nfn old(){ todo() }\nfn added(){ todo() }\n";
    fs::write(root.join("src/lib.emel"), old).unwrap();
    let r = lint(root, &["--new-only"], 1);
    assert_eq!(r["comparison"]["existing"], 1);
    assert_eq!(r["comparison"]["new"], 1);
    assert_eq!(r["comparison"]["suppressed"], 1);
    assert!(ids(&r).contains(&"EL001"));
    assert!(ids(&r).iter().any(|id| id.starts_with("EL5")));
    let unchanged = lint(root, &["--only", "EL001", "--new-only", "--limit", "1"], 1);
    assert_eq!(location(&unchanged, 0)["start"]["line"], 3);
    fs::write(root.join("src/lib.emel"), "fn old(){ todo() }").unwrap();
    let r = lint(root, &["--new-only"], 0);
    assert!(ids(&r).iter().all(|id| id.starts_with("EL5")));
    assert!(!ids(&r).is_empty());
    lint(root, &["--new-only", "--deny-review"], 1);
}

#[test]
fn a_guard_only_moves_with_its_actual_parameter() {
    let old = r#"pub error Invalid
pub fn safe(a: Int, b: Int) -> Int fails Invalid {
  if a < 0 { fail Invalid }
  a + b
}
"#;
    let split = r#"pub error Invalid
fn checked(v: Int) -> Int fails Invalid {
  if v < 0 { fail Invalid }
  v
}
pub fn safe(a: Int, b: Int) -> Int fails Invalid {
  clean = checked(a)
  clean + b
}
"#;
    let ok = changes(old, split);
    assert!(!ids(&ok).contains(&"EL509"));
    for incorrect in [
        old.replace("if a <", "if b <"),
        split.replace("checked(a)", "checked(b)"),
        split.replace("checked(a)", "a"),
    ] {
        assert!(
            ids(&changes(old, &incorrect)).contains(&"EL509"),
            "{incorrect}"
        );
    }
}

#[test]
fn another_test_still_reaching_the_subject_does_not_mask_a_bypass() {
    let old = r#"pub fn price(n: Int) { n + 2 }
pub fn dummy(n: Int) { n * 3 }
@test
fn first() { assert price(1) == 3 }
@test
fn second() { assert price(2) == 4 }
"#;
    let bypass = old.replace("price(1)", "dummy(1)");
    assert!(ids(&changes(old, &bypass)).contains(&"EL508"));
    let delegated = old.replace("price(1)", "helper(1)") + "\nfn helper(n: Int) { price(n) }\n";
    assert!(!ids(&changes(old, &delegated)).contains(&"EL508"));
}

#[test]
fn branches_in_new_public_functions_and_short_circuits_need_test_attention() {
    let old = "pub fn ok(n: Int) -> Bool { n > 5 }\n";
    let new = "pub fn choose(b: Bool) -> Int { if b { 1 } else { 2 } }\n";
    let mut code = old.replace("n > 5", "n > 5 && n < 15") + new;
    assert_eq!(
        ids(&changes(old, &code))
            .iter()
            .filter(|id| **id == "EL512")
            .count(),
        2
    );
    code.push_str("@test\nfn behavior() {\n  assert ok(8)\n  assert choose(False) == 2\n}\n");
    assert!(!ids(&changes(old, &code)).contains(&"EL512"));
}

#[test]
fn replaced_calculations_follow_local_bindings() {
    let old = "pub fn total(n: Int) -> Int {\n  cost = n * 3\n  cost + 1\n}\n";
    let now = "pub fn total(n: Int) -> Int { 13 }\n";
    assert_eq!(ids(&changes(old, now)), ["EL511"]);
}

#[test]
fn a_relaxed_saved_baseline_cannot_hide_its_own_change() {
    let temp = repo(&[("src/lib.emel", "fn f() { 1 }")]);
    let root = temp.path();
    let history = root.join("accepted.json");
    let file = history.to_str().unwrap();
    path(root, &["--write-baseline", file], 0);
    commit(root);
    fs::write(root.join("src/lib.emel"), "fn f(){ todo() }").unwrap();
    let fresh = lint(root, &["--baseline", file, "--new-only"], 1);
    assert_eq!(ids(&fresh), ["EL001"]);
    path(root, &["--write-baseline", file], 1);
    let revised = lint(root, &["--baseline", file, "--new-only"], 0);
    assert_eq!(ids(&revised), ["EL515"]);
    assert_eq!(revised["comparison"]["suppressed"], 1);
    assert_eq!(location(&revised, 0)["path"], "accepted.json");
    let denied = lint(
        root,
        &["--baseline", file, "--new-only", "--deny-review"],
        1,
    );
    assert_eq!(ids(&denied), ["EL515"]);
    let plain = lint(root, &["--baseline", file], 1);
    assert_eq!(ids(&plain), ["EL001"]);
    commit(root);
    let unchanged = lint(root, &["--baseline", file, "--new-only"], 0);
    assert!(ids(&unchanged).is_empty());
}

#[test]
fn the_full_catalogue_runs_with_a_local_history_and_complete_policy() {
    let policy = concat!(
        "allowed_paths = ['src/']\n",
        include_str!("../cases/advanced/policy/emela-lint.toml")
    );
    let temp = repo(&[
        (
            "src/lib.emel",
            "import Store\npub fn item(n: Int) { Store.read(n) + 1 }",
        ),
        ("src/store.emel", "pub fn read(n: Int) { n * 2 }"),
        ("emela-lint.toml", policy),
    ]);
    let root = temp.path();
    let config = root.join("emela-lint.toml");
    let report = lint(
        root,
        &[
            "--review",
            "--audit-suppressions",
            "--config",
            config.to_str().unwrap(),
        ],
        0,
    );
    let active = report["active_rules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| id.as_str().unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(active.len(), 112);
    assert!(report.get("unavailable_rules").is_none());
    assert_eq!(ids(&report), ["EL651", "EL658"]);
    assert_eq!(report["summary"]["blocking"], 0);
}

#[test]
fn newly_created_baselines_and_self_approval_cannot_hide_the_change() {
    let tmp = repo(&[("src/lib.emel", "fn ship() { 1 }")]);
    let root = tmp.path();
    fs::write(root.join("src/lib.emel"), "fn ship() { todo() }").unwrap();
    let baseline = root.join("allowed.json");
    let file = baseline.to_str().unwrap();
    let original = path(root, &["--write-baseline", file], 1);
    let r = lint(
        root,
        &["--baseline", file, "--new-only", "--deny-review"],
        1,
    );
    assert_eq!(ids(&r), ["EL515"]);
    assert!(
        r["diagnostics"][0]["related"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let explicit = lint(
        root,
        &[
            "--audit-suppressions",
            "--only",
            "EL001",
            "--baseline",
            file,
            "--new-only",
        ],
        0,
    );
    assert_eq!(ids(&explicit), ["EL515", "EL701"]);
    assert_eq!(explicit["audit"]["suppressed"], 1);
    assert_eq!(explicit["audit"]["baseline_compared"], true);
    assert_eq!(explicit["baseline"]["is_head"], true);
    let cfg = root.join("emela-lint.toml");
    let name = cfg.to_str().unwrap();
    let policy = format!(
        "[[exception]]\nvia='baseline'\nid='EL001'\npath='src/lib.emel'\nreason='temporary adapter'\nexpires=2099-01-01\nmax_count=1\nfingerprint={}\nemela_revision={}\n",
        original["diagnostics"][0]["fingerprint"], original["emela_revision"]
    );
    fs::write(&cfg, &policy).unwrap();
    let with_policy = [
        "--audit-suppressions",
        "--config",
        name,
        "--baseline",
        file,
        "--new-only",
    ];
    let both = lint(root, &with_policy, 0);
    assert_eq!(ids(&both), ["EL515", "EL515"]);
    assert_eq!(both["audit"]["policy_compared"], true);
    assert_eq!(both["audit"]["entries"][0]["issues"], serde_json::json!([]));
    assert_eq!(both["summary"]["blocking"], 0);
    commit(root);
    let approved = lint(root, &with_policy, 0);
    assert!(ids(&approved).is_empty());
    for weaker in [
        policy.replace("2099-01-01", "2099-02-01"),
        policy.replace("max_count=1", "max_count=2"),
        policy.replace("src/lib.emel", "src/other.emel"),
        String::new(),
    ] {
        fs::write(&cfg, weaker).unwrap();
        let r = lint(root, &[&with_policy[..], &["--deny-review"]].concat(), 1);
        assert!(ids(&r).contains(&"EL515"), "{r}");
    }
    fs::remove_file(&cfg).unwrap();
    let removed = lint(
        root,
        &["--audit-suppressions", "--baseline", file, "--new-only"],
        0,
    );
    assert!(ids(&removed).contains(&"EL515"));
    assert!(ids(&removed).contains(&"EL701"));
}

#[test]
fn audit_uses_the_old_location_of_a_deleted_test_and_does_not_audit_git_history_as_an_exclusion() {
    let tmp = repo(&[
        ("src/lib.emel", "fn library() { todo() }"),
        (
            "src/scenario.emel",
            "@test\nfn example() { assert 2 + 3 == 5 }",
        ),
    ]);
    let root = tmp.path();
    fs::remove_file(root.join("src/scenario.emel")).unwrap();
    let report = lint(
        root,
        &["--audit-suppressions", "--ignore", "EL502", "--new-only"],
        0,
    );
    assert_eq!(report["comparison"]["suppressed"], 1);
    assert_eq!(report["audit"]["suppressed"], 1);
    assert_eq!(report["audit"]["entries"][0]["path"], "src/scenario.emel");
    assert_eq!(report["audit"]["entries"][0]["id"], "EL502");
    let issue = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == "EL701")
        .unwrap();
    assert!(issue["location"].is_null());
    assert_eq!(issue["related"][0]["role"], "baseline_suppression");
    assert_eq!(issue["related"][0]["location"]["path"], "src/scenario.emel");
    fs::write(root.join("p.toml"),"[[exception]]\nvia='ignore'\nid='EL502'\npath='src/scenario.emel'\nreason='moved to external suite'\nexpires=2099-01-01\nmax_count=1\n").unwrap();
    let r = lint(
        root,
        &[
            "--audit-suppressions",
            "--ignore",
            "EL502",
            "--new-only",
            "--config",
            root.join("p.toml").to_str().unwrap(),
        ],
        0,
    );
    assert_eq!(ids(&r), ["EL515"]);
}
