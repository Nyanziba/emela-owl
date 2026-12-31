mod common;
use common::*;
use serde_json::json;

const CLONES: &str = "
fn original(n: Int) { (n + 3) * 5 - 7 }
fn repeated(k: Int) { (k + 3) * 5 - 7 }
";

#[test]
fn selection_and_blocking_are_independent() {
    let quiet = stdin(CLONES, &[], 0);
    assert!(ids(&quiet).is_empty());
    for flags in [&["--review"][..], &["--only", "EL103"]] {
        let report = stdin(CLONES, flags, 0);
        assert_eq!(ids(&report), ["EL103"]);
        assert_eq!(report["diagnostics"][0]["blocking"], false);
        assert_eq!(report["summary"]["review"], 1);
    }
    for flags in [
        &["--deny-review"][..],
        &["--only", "EL103", "--deny-review"],
    ] {
        let report = stdin(CLONES, flags, 1);
        assert_eq!(ids(&report), ["EL103"]);
        assert_eq!(report["diagnostics"][0]["blocking"], true);
    }
    let ignored = stdin(CLONES, &["--deny-review", "--ignore", "EL103,EL002"], 0);
    assert_eq!(ignored["ignored"], json!({"EL002":0,"EL103":1}));
    assert!(ids(&ignored).is_empty());
}

#[test]
fn limit_never_changes_the_gate() {
    let report = stdin(
        "fn alpha() { panic(\"todo\") }\nfn beta() { todo() }\n@test\nfn test() {}",
        &["--review", "--limit", "1"],
        1,
    );
    assert_eq!(ids(&report), ["EL102"]);
    assert_eq!(
        report["summary"],
        json!({"total":3,"omitted":2,"blocking":2,"review":1,"errors":0})
    );
    assert_eq!(report["files"], 1);
}

#[test]
fn malformed_cli_and_input_are_never_clean() {
    for args in [
        &["--only", "EL999"][..],
        &["--ignore", ""],
        &["--only", "EL002,"],
        &["--only", "EL101", "--ignore", "EL101"],
        &["--limit", "0"],
        &["--limit", "-2"],
        &["--bogus"],
    ] {
        let out = json(cmd().args(args).arg("--json").output().unwrap(), 2);
        assert_eq!(out["summary"]["errors"], 1);
        assert_eq!(out["diagnostics"][0]["source"], "cli");
    }
    for source in [
        "fn bad() { missing() }",
        "fn broken( {",
        "fn bad() -> Int { \"wrong\" }\nfn unfinished() { todo() }",
    ] {
        let report = stdin(source, &["--review"], 2);
        assert!(
            report["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .all(|d| d["source"] == "emela")
        );
        assert!(report["summary"]["errors"].as_u64().unwrap() > 0);
    }
    let no_text = json(run(cmd().args(["-", "--json"]), &[0xff, 0xfe]), 2);
    assert_eq!(no_text["diagnostics"][0]["source"], "cli");
    let temp = project(&[]);
    let empty = path(temp.path(), &[], 2);
    assert_eq!(empty["files"], 0);
    assert_eq!(empty["summary"]["errors"], 1);
    path(&temp.path().join("missing.emel"), &[], 2);
}

#[test]
fn spans_are_half_open_and_match_utf8_and_crlf() {
    let source = "# header\r\nfn pair() { (\"日本🙂\", todo()) }\r\n";
    let report = stdin(source, &[], 1);
    let at = location(&report, 0);
    let byte = source.find("todo()").unwrap();
    let column = source[..byte].lines().last().unwrap().chars().count() + 1;
    assert_eq!(at["start"], json!({"line":2,"column":column,"byte":byte}));
    assert_eq!(at["end"], json!({"line":2,"column":column+6,"byte":byte+6}));
    assert_eq!(at["path"], "stdin.emel");
    assert!(!report.to_string().contains("日本"));
}

#[test]
fn project_scope_is_deterministic_and_read_only() {
    let temp = project(&[
        ("src/lib.emel", "pub fn value() { todo() }"),
        ("test/checks.emel", "@test\nfn empty() {}"),
        ("unused.emel", "fn broken("),
    ]);
    let root = temp.path().canonicalize().unwrap();
    let before = snapshots(&root);
    let one = cmd()
        .current_dir(&root)
        .args(["--json", "--review"])
        .output()
        .unwrap();
    let two = cmd()
        .arg(root.join("src"))
        .args(["--json", "--review"])
        .output()
        .unwrap();
    assert_eq!(one.stdout, two.stdout);
    let report = json(one, 1);
    assert_eq!(ids(&report), ["EL001", "EL003"]);
    assert_eq!(report["files"], 2);
    assert_eq!(location(&report, 0)["path"], "src/lib.emel");
    assert_eq!(location(&report, 1)["path"], "test/checks.emel");
    assert_eq!(before, snapshots(&root));
}

#[test]
fn plain_text_help_and_catalogue() {
    let out = run(cmd().arg("-"), b"fn unfinished() { todo() }");
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8(out.stdout).unwrap();
    for s in ["stdin.emel:1:", "EL001", "todo", "help:"] {
        assert!(text.contains(s), "{text}");
    }
    let out = cmd().args(["--list-rules", "--json"]).output().unwrap();
    assert!(out.status.success());
    let catalogue: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let rules = catalogue["rules"].as_array().unwrap();
    assert_eq!(rules.len(), 112);
    assert_eq!(
        rules.iter().filter(|r| r["requires_audit"] == true).count(),
        4
    );
    assert_eq!(
        rules.iter().filter(|r| r["requires_diff"] == true).count(),
        18
    );
    assert_eq!(rules.iter().filter(|r| r["level"] == "warning").count(), 6);
    let help = cmd().arg("--help").output().unwrap();
    assert!(help.status.success());
    assert!(
        String::from_utf8(help.stdout)
            .unwrap()
            .contains("--deny-review")
    );
}

#[test]
fn long_version_identifies_the_checked_frontend() {
    let report = stdin("fn one() { 1 }", &[], 0);
    let version = cmd().arg("--version").output().unwrap();
    assert!(version.status.success());
    let version = String::from_utf8(version.stdout).unwrap();
    let frontend = if cfg!(feature = "emela-0-29") {
        "0.29.3"
    } else {
        "0.30.0"
    };
    let revision = report["emela_revision"].as_str().unwrap();
    assert!(
        version.contains(&format!("(Emela {frontend} {revision})")),
        "{version}"
    );
}

#[test]
fn untrusted_paths_cannot_add_terminal_escapes_or_diagnostic_lines() {
    let dir = tempfile::tempdir().unwrap();
    let filename = dir.path().join("bad\u{1b}[31m\nname.emel");
    let output = cmd().arg(filename).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(!text.contains('\u{1b}'));
    assert!(!text.contains("\nname.emel"));
    assert!(text.contains("Inspection incomplete."));
}
