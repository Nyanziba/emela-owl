mod common;
use common::*;
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader},
    path::Path,
    process::{Child, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

struct Watch(Child, mpsc::Receiver<String>);

impl Watch {
    fn open(root: &Path, flags: &[&str]) -> Self {
        let mut child = cmd()
            .args(["--watch", "--json-lines"])
            .arg(root)
            .args(flags)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Self(child, rx)
    }
    fn next(&self, code: i32) -> Value {
        let line = self.1.recv_timeout(Duration::from_secs(15)).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["exit_code"], code, "{line}");
        v
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn watch_recovers_after_errors_observes_additions_and_ignores_unrelated_files() {
    let temp = project(&[("src/lib.emel", "fn f() { 42 }")]);
    let root = temp.path();
    let watch = Watch::open(root, &[]);
    watch.next(0);
    fs::write(root.join("readme.md"), "not a source").unwrap();
    assert!(matches!(
        watch.1.recv_timeout(Duration::from_millis(900)),
        Err(mpsc::RecvTimeoutError::Timeout)
    ));
    let helper = root.join("src/added.emel");
    fs::write(&helper, "fn g() { todo() }").unwrap();
    assert_eq!(ids(&watch.next(1)), ["EL001"]);
    fs::write(&helper, "fn g() { missing() }").unwrap();
    watch.next(2);
    fs::remove_file(&helper).unwrap();
    watch.next(0);
}

#[test]
fn watch_reloads_configuration_in_both_directions_and_checks_baselines() {
    let temp = project(&[(
        "src/lib.emel",
        "fn f(b: Bool) { if b { True } else { False } }",
    )]);
    let policy = temp.path().join("emela-lint.toml");
    fs::write(&policy, "review = true").unwrap();
    let baseline = temp.path().join("baseline.json");
    let args = [
        "--config",
        policy.to_str().unwrap(),
        "--baseline",
        baseline.to_str().unwrap(),
        "--new-only",
    ];
    let watch = Watch::open(temp.path(), &args);
    assert!(ids(&watch.next(2)).contains(&"BASE001"));
    path(temp.path(), &["--write-baseline", args[3]], 0);
    assert_eq!(ids(&watch.next(0)), ["EL619"]);
    fs::write(&policy, "review = false").unwrap();
    assert!(ids(&watch.next(0)).is_empty());
    fs::write(&policy, "bad_key = true").unwrap();
    assert_eq!(ids(&watch.next(2)), ["CONFIG001"]);
    fs::write(&policy, "review = true").unwrap();
    assert_eq!(ids(&watch.next(0)), ["EL619"]);
}

#[test]
fn watch_observes_local_pome_replacements() {
    let temp = project(&[
        ("src/lib.emel", "fn f(){ 7 }"),
        (
            "Pome.lock",
            include_str!("../cases/advanced/diff/changed/Pome.lock"),
        ),
        ("extra/src/lib.emel", "pub fn size(n: Int) { n + 2 }"),
        (
            "extra/Pome.toml",
            include_str!("../cases/advanced/diff/changed/extra/Pome.toml"),
        ),
        (
            "Pome.toml",
            include_str!("../cases/advanced/diff/changed/Pome.toml"),
        ),
    ]);
    let watch = Watch::open(temp.path(), &[]);
    watch.next(0);
    // Even an unused dependency may later be imported by an edited module.
    fs::write(
        temp.path().join("extra/src/lib.emel"),
        "pub fn size(n: Int) { n + 3 }",
    )
    .unwrap();
    watch.next(0);
}

#[test]
fn watch_requires_read_only_streaming_modes() {
    for args in [
        &["--watch", "--json"][..],
        &["--watch", "--json-lines", "--fix"],
        &["--watch", "--json-lines", "-"],
        &["--json-lines"],
    ] {
        let r = cmd().args(args).output().unwrap();
        json(r, 2);
    }
}

#[test]
fn standalone_watch_follows_imported_siblings_without_scanning_subdirectories() {
    let temp = tempfile::tempdir().unwrap();
    let main = temp.path().join("main.emel");
    let util = temp.path().join("util.emel");
    fs::write(&main, "import Util\nfn main() { assert Util.value() == 7 }").unwrap();
    let watch = Watch::open(&main, &[]);
    watch.next(2);
    fs::write(&util, "pub fn value() -> Int { todo() }").unwrap();
    assert_eq!(ids(&watch.next(1)), ["EL001"]);
    fs::create_dir(temp.path().join("other")).unwrap();
    fs::write(temp.path().join("other/util.emel"), "fn broken(").unwrap();
    assert!(matches!(
        watch.1.recv_timeout(Duration::from_millis(900)),
        Err(mpsc::RecvTimeoutError::Timeout)
    ));
    fs::write(&util, "pub fn value() -> Int { 7 }").unwrap();
    watch.next(0);
    fs::remove_file(&util).unwrap();
    watch.next(2);
}

#[test]
fn watch_applies_the_official_gate_on_each_inspection() {
    let temp = project(&[("src/lib.emel", "pub fn answer() -> Int { 42 }")]);
    let root = temp.path();
    let watch = Watch::open(root, &["--deny-official"]);
    assert_eq!(watch.next(0)["official"]["deny"], true);
    fs::write(root.join("Pome.toml"), "[pome]\nlicense = \"MIT OR\"\n").unwrap();
    assert_eq!(ids(&watch.next(1)), ["W2303"]);
    fs::write(root.join("Pome.toml"), "").unwrap();
    assert!(ids(&watch.next(0)).is_empty());
}

#[test]
fn watch_rechecks_audit_policy_and_keeps_full_counts() {
    let tmp = project(&[
        (
            "src/lib.emel",
            include_str!("../cases/integration/audit/src/lib.emel"),
        ),
        (
            "policy.toml",
            include_str!("../cases/integration/audit/approved.toml"),
        ),
    ]);
    let file = tmp.path().join("policy.toml");
    let watch = Watch::open(
        tmp.path(),
        &[
            "--deny-review",
            "--audit-suppressions",
            "--ignore",
            "EL001",
            "--limit",
            "1",
            "--config",
            file.to_str().unwrap(),
        ],
    );
    let r = watch.next(0);
    assert_eq!(r["audit"]["suppressed"], 2);
    fs::write(
        &file,
        include_str!("../cases/integration/audit/expired.toml"),
    )
    .unwrap();
    let r = watch.next(1);
    assert_eq!(r["summary"]["blocking"], 4);
    assert_eq!(r["summary"]["omitted"], 3);
    fs::write(&file, "").unwrap();
    assert_eq!(ids(&watch.next(1)), ["EL701"]);
}
