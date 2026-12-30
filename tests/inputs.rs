mod common;
use common::*;

#[test]
fn local_dependencies_are_checked_but_never_linted() {
    let temp = project(&[
        (
            "Pome.toml",
            r#"
[pome]
name = "github.com/example/app"
version = "0.1.0"
emela = "0.29.2"
[dev-dependencies]
"github.com/example/tools" = "v0.1.0"
[replace]
"github.com/example/tools" = { path = "dep" }
"#,
        ),
        ("Pome.lock", "version = 1\n"),
        (
            "dep/Pome.toml",
            r#"
[pome]
name = "github.com/example/tools"
module = "Tools"
emela = "0.29.2"
version = "0.1.0"
"#,
        ),
        ("dep/src/lib.emel", "pub fn placeholder() -> Int { todo() }"),
        ("src/lib.emel", "pub fn answer() -> Int { 5 }"),
        (
            "test/checks.emel",
            "import Tools\n@test\nfn run() { assert Tools.placeholder() == 3 }",
        ),
    ]);
    let before = snapshots(temp.path());
    let report = path(temp.path(), &["--review"], 0);
    assert_eq!(report["files"], 2);
    assert!(ids(&report).is_empty());
    assert_eq!(snapshots(temp.path()), before);
}

#[test]
fn missing_lock_is_incomplete_not_silently_ignored() {
    let temp = project(&[
        (
            "Pome.toml",
            r#"
[pome]
name = "github.com/example/app"
version = "0.1.0"
emela = "0.29.2"
[dependencies]
"github.com/example/tools" = "v0.1.0"
"#,
        ),
        ("src/lib.emel", "fn work() { todo() }"),
    ]);
    let before = snapshots(temp.path());
    let report = path(temp.path(), &[], 2);
    assert_eq!(report["summary"]["errors"], 1);
    assert!(
        report["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("Pome.lock")
    );
    assert_eq!(before, snapshots(temp.path()));
}

#[test]
fn single_file_lints_reached_siblings_only() {
    let tmp = tempfile::tempdir().unwrap();
    for (name, source) in [
        (
            "main.emel",
            "import Util\nfn main() { assert Util.value() == 7 }",
        ),
        ("util.emel", "pub fn value() -> Int { todo() }"),
        ("other.emel", "fn broken("),
    ] {
        std::fs::write(tmp.path().join(name), source).unwrap();
    }
    let report = path(&tmp.path().join("main.emel"), &[], 1);
    assert_eq!(report["files"], 2);
    assert_eq!(ids(&report), ["EL001"]);
    assert_eq!(location(&report, 0)["path"], "util.emel");
}

#[test]
fn project_can_lack_an_entry_and_declare_experiments() {
    let (feature, function) = if cfg!(feature = "emela-0-29") {
        ("unsigned-int", "fn check(n: UInt) -> UInt { n }")
    } else {
        (
            "ensure",
            "fn check(b: Bool) {\n  ensure b instead { 0 }\n  1\n}",
        )
    };
    let source = format!("{function}\nfn stub() {{ todo() }}");
    let tmp = project(&[("src/util.emel", &source)]);
    path(tmp.path(), &[], 2);
    let report = path(tmp.path(), &[&format!("--experimental-{feature}")], 1);
    assert_eq!(ids(&report), ["EL001"]);
    std::fs::write(
        tmp.path().join("Pome.toml"),
        format!("[experimental]\n{feature} = true\n"),
    )
    .unwrap();
    assert_eq!(ids(&path(tmp.path(), &[], 1)), ["EL001"]);
}

#[test]
fn a_locked_but_uncached_dependency_requires_preparation_and_creates_no_cache() {
    let temp = project(&[
        (
            "Pome.toml",
            r#"
[pome]
name = "github.com/example/app"
version = "0.1.0"
emela = "0.29.2"
[dependencies]
"github.com/example/tools" = "v0.1.0"
"#,
        ),
        (
            "Pome.lock",
            r#"
version = 1
[[pome]]
path = "github.com/example/tools"
version = "v0.1.0"
commit = "0123456789abcdef0123456789abcdef01234567"
hash = "h1:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="
manifest = "h1:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="
"#,
        ),
        ("src/lib.emel", "fn unfinished() { todo() }"),
    ]);
    let root = temp.path();
    let before = snapshots(root);
    let cache = root.join("empty-cache");
    let report = json(
        cmd()
            .env("EMELA_POME_CACHE", &cache)
            .env("EMELA_POMEPROXY", "off")
            .arg(root)
            .arg("--json")
            .output()
            .unwrap(),
        2,
    );
    assert_eq!(ids(&report), ["CLI003"]);
    assert!(
        report["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("github.com/example/tools")
    );
    assert!(!cache.exists());
    assert_eq!(before, snapshots(root));
}

#[test]
fn library_override_follows_the_selected_compiler() {
    let temp = tempfile::tempdir().unwrap();
    let output = run(
        cmd()
            .env("EMELA_LIB_DIR", temp.path().join("missing"))
            .args(["--json", "-"]),
        b"fn stub() { todo() }",
    );
    if cfg!(feature = "emela-0-29") {
        assert_eq!(ids(&json(output, 1)), ["EL001"]);
    } else {
        assert_eq!(ids(&json(output, 2)), ["E9001"]);
    }
}
