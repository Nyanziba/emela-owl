mod common;
use common::*;
use serde_json::{Value, json};
use std::fs;

#[test]
fn line_shifts_duplicates_and_resolutions_before_limits() {
    let tmp = tempfile::tempdir().unwrap();
    let b = tmp.path().join("history.json");
    let file = b.to_str().unwrap();
    let saved = stdin(
        "fn unfinished() { (todo(), todo()) }\nfn gone() { todo() }",
        &["--write-baseline", file, "--limit", "1"],
        1,
    );
    assert_eq!(saved["summary"]["omitted"], 2);
    let text = fs::read_to_string(&b).unwrap();
    assert!(!text.contains("unfinished"));
    let data: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(data["entries"].as_array().unwrap().len(), 2);
    assert!(
        data["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["count"] == 2)
    );
    let current = "# 日本🙂\r\n\r\nfn unfinished() { ( todo( ), todo(), todo()) }\r\n";
    let compared = stdin(current, &["--baseline", file], 1);
    assert_eq!(
        compared["comparison"],
        json!({"source":file,"new":1,"existing":2,"suppressed":0,"resolved":1,"unassessed":0})
    );
    let delta = stdin(
        current,
        &["--baseline", file, "--new-only", "--limit", "1"],
        1,
    );
    assert_eq!(ids(&delta), ["EL001"]);
    assert_eq!(delta["diagnostics"][0]["status"], "new");
    assert_eq!(delta["comparison"]["suppressed"], 2);
    assert_eq!(delta["summary"]["omitted"], 0);
    assert!(
        ids(&stdin(
            "fn unfinished() { todo() }",
            &["--baseline", file, "--new-only"],
            0
        ))
        .is_empty()
    );
    assert_eq!(fs::read_to_string(&b).unwrap(), text);
}

#[test]
fn changed_function_or_changed_evidence_stays_visible() {
    let tmp = tempfile::tempdir().unwrap();
    let b = tmp.path().join("base");
    let name = b.to_str().unwrap();
    stdin(
        "fn f(n: Int) { if n > 0 { n + 3 } else { n + 3 } }",
        &["--write-baseline", name],
        1,
    );
    for src in [
        "fn different(n: Int) { if n > 0 { n + 3 } else { n + 3 } }",
        "fn f(n: Int) { if n > 0 { n + 4 } else { n + 4 } }",
    ] {
        let r = stdin(src, &["--baseline", name, "--new-only"], 1);
        assert_eq!(ids(&r), ["EL005"]);
        assert_eq!(r["comparison"]["resolved"], 1);
    }
}

#[test]
fn baselines_are_validated_cannot_suppress_errors_and_never_clobber_other_data() {
    let tmp = tempfile::tempdir().unwrap();
    let b = tmp.path().join("base");
    let file = b.to_str().unwrap();
    let source = "fn f() { todo() }";
    stdin(source, &["--write-baseline", file], 1);
    let bytes = fs::read(&b).unwrap();
    let original: Value = serde_json::from_slice(&bytes).unwrap();
    for flags in [
        &["--write-baseline", file][..],
        &["--baseline", file, "--new-only"],
    ] {
        let r = stdin("fn x() { missing() }", flags, 2);
        assert_eq!(r["diagnostics"][0]["source"], "emela");
        assert_eq!(fs::read(&b).unwrap(), bytes);
    }
    let entry = &original["entries"][0];
    for invalid in [
        json!("a user's document"),
        json!({"version":1,"entries":[]}),
        json!({"version":1,"emela_revision":original["emela_revision"],"entries":[entry,entry]}),
        json!({"version":1,"emela_revision":"mismatch","entries":[]}),
        json!({"version":3,"emela_revision":original["emela_revision"],"entries":[]}),
    ] {
        let content = invalid.to_string();
        fs::write(&b, &content).unwrap();
        for flags in [
            &["--baseline", file, "--new-only"][..],
            &["--write-baseline", file],
        ] {
            let r = stdin(source, flags, 2);
            assert_eq!(ids(&r), ["BASE001", "EL001"]);
            assert_eq!(fs::read_to_string(&b).unwrap(), content);
        }
    }
    for (key, value) in [
        ("unexpected", json!(1)),
        ("fingerprint", json!("bad")),
        ("count", json!(0)),
        ("id", json!("EL501")),
        ("id", json!("EL999")),
    ] {
        let mut data = original.clone();
        data["entries"][0][key] = value;
        fs::write(&b, data.to_string()).unwrap();
        stdin(source, &["--baseline", file], 2);
    }
    stdin(source, &["--new-only"], 2);
}

#[test]
fn partial_updates_preserve_inactive_rules_and_gate_only_matching_scope() {
    let tmp = tempfile::tempdir().unwrap();
    let b = tmp.path().join("base");
    let name = b.to_str().unwrap();
    let src = "fn f() { todo() }\n@test\nfn ok() { assert True }";
    stdin(src, &["--write-baseline", name], 1);
    stdin(
        "fn f() { 42 }",
        &["--write-baseline", name, "--only", "EL001"],
        0,
    );
    let r = stdin(src, &["--baseline", name, "--new-only"], 1);
    assert_eq!(ids(&r), ["EL001"]);
    assert_eq!(r["comparison"]["existing"], 1);
    let r = stdin(
        "fn f(){ 42 }",
        &["--baseline", name, "--ignore", "EL002"],
        0,
    );
    assert_eq!(r["comparison"]["resolved"], 0);
}

#[test]
fn sarif_locations_use_uri_escaping_unicode_and_separate_failure_from_gate() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("one.emel");
    fs::write(&p, "fn x() { (\"a🙂\", todo()) }\r\n").unwrap();
    let out = cmd().arg(&p).arg("--sarif").output().unwrap();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let log: Value = serde_json::from_slice(&out.stdout).unwrap();
    let run = &log["runs"][0];
    assert_eq!(log["version"], "2.1.0");
    assert_eq!(run["invocations"][0]["executionSuccessful"], true);
    assert_eq!(run["columnKind"], "unicodeCodePoints");
    let r = &run["results"][0];
    assert_eq!(r["ruleId"], "EL001");
    let loc = &r["locations"][0]["physicalLocation"];
    assert_eq!(loc["region"]["startColumn"], 17);
    assert_eq!(loc["region"]["endColumn"], 23);
    assert!(
        loc["artifactLocation"]["uri"]
            .as_str()
            .unwrap()
            .ends_with("one.emel")
    );
    let error = cmd().args(["--sarif", "--invalid"]).output().unwrap();
    assert_eq!(error.status.code(), Some(2));
    let log: Value = serde_json::from_slice(&error.stdout).unwrap();
    assert_eq!(
        log["runs"][0]["invocations"][0]["executionSuccessful"],
        false
    );
    assert_eq!(log["runs"][0]["results"][0]["ruleId"], "CLI001");
}

#[test]
fn explain_is_embedded_and_does_not_need_a_project() {
    let tmp = tempfile::tempdir().unwrap();
    let out = cmd()
        .current_dir(tmp.path())
        .args(["--explain", "EL601", "--json"])
        .output()
        .unwrap();
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(data["rules"][0]["id"], "EL601");
    assert_eq!(data["rules"].as_array().unwrap().len(), 1);
    assert_eq!(data["examples"].as_array().unwrap().len(), 2);
    for example in data["examples"].as_array().unwrap() {
        assert!(example["source"].as_str().unwrap().contains("fn "));
    }
    for args in [
        &["--explain", "EL901"][..],
        &["--explain", "EL601", "."],
        &["--sarif", "--json"],
    ] {
        json(cmd().args(args).arg("--json").output().unwrap(), 2);
    }
}
