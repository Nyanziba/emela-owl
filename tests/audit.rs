mod common;
use common::*;
use serde_json::{Value, json};
use std::{fs, path::Path};

const VALID: &str = include_str!("../cases/integration/audit/approved.toml");
const BAD: &str = include_str!("../cases/integration/audit/expired.toml");

fn approved_baseline(entry: &Value, rev: &str) -> String {
    format!(
        "[[exception]]\nvia='baseline'\nid='EL001'\npath='src/lib.emel'\nreason='Stub migration'\nexpires=2099-12-31\nmax_count=1\nfingerprint='{}'\nemela_revision='{rev}'\n",
        entry["fingerprint"].as_str().unwrap()
    )
}

#[test]
fn count_before_limit_and_only_deny_review_gates_the_audit() {
    let root = Path::new("cases/integration/audit");
    let bad = "cases/integration/audit/expired.toml";
    let good = "cases/integration/audit/approved.toml";
    let args = ["--config", bad, "--ignore", "EL001"];
    let r = path(root, &args, 0);
    let mut ds = ids(&r);
    ds.sort();
    assert_eq!(ds, ["EL701", "EL702", "EL703", "EL704"]);
    assert_eq!(r["ignored"]["EL001"], 2);
    assert_eq!(r["audit"]["suppressed"], 2);
    assert_eq!(r["audit"]["entries"][0]["matched"], 2);
    assert_eq!(r["audit"]["entries"][0]["expires"], "2020-02-29");
    assert_eq!(r["audit"]["entries"][1]["status"], "unused");
    assert_eq!(r["audit"]["policy_compared"], false);
    let denied = path(
        root,
        &[&args[..], &["--deny-review", "--limit", "1"]].concat(),
        1,
    );
    assert_eq!(denied["summary"]["blocking"], 4);
    assert_eq!(denied["summary"]["omitted"], 3);
    assert_eq!(denied["audit"], r["audit"]);
    let ok = path(
        root,
        &["--config", good, "--ignore", "EL001", "--deny-review"],
        0,
    );
    assert_eq!(ok["audit"]["entries"][0]["suppressed"], 2);
    assert!(ids(&ok).is_empty());
    let still_visible = path(root, &["--config", good], 1);
    assert_eq!(ids(&still_visible), ["EL001", "EL001"]);
    assert_eq!(still_visible["audit"]["entries"][0]["status"], "matched");
    assert_eq!(still_visible["audit"]["suppressed"], 0);
    let sarif = cmd().arg(root).args(args).arg("--sarif").output().unwrap();
    let sarif: Value = serde_json::from_slice(&sarif.stdout).unwrap();
    assert_eq!(sarif["runs"][0]["properties"]["audit"], r["audit"]);
}

#[test]
fn absence_of_config_never_authorizes_an_explicit_audit() {
    let bad = stdin(
        "fn x() { todo() }",
        &["--audit-suppressions", "--ignore", "EL001"],
        0,
    );
    assert_eq!(ids(&bad), ["EL701"]);
    assert_eq!(bad["audit"]["entries"][0]["path"], "stdin.emel");
    assert_eq!(bad["audit"]["entries"][0]["suppressed"], 1);
    let r = stdin(
        "fn x() { 1 }",
        &["--audit-suppressions", "--ignore", "EL001", "--deny-review"],
        1,
    );
    assert_eq!(ids(&r), ["EL704"]);
    let unavailable = stdin(
        "fn x() { 1 }",
        &["--audit-suppressions", "--ignore", "EL502"],
        0,
    );
    assert!(ids(&unavailable).is_empty());
    assert_eq!(unavailable["audit"]["entries"][0]["status"], "unassessed");
    let broken = stdin(
        "fn x(){ unknown() }",
        &["--ignore", "EL001", "--audit-suppressions"],
        2,
    );
    assert!(broken.get("audit").is_none());
    assert_eq!(ids(&broken), ["E2101"]);
    for id in ["EL701", "EL702", "EL703", "EL704", "EL515"] {
        let r = stdin("fn x(){ 2 }", &["--audit-suppressions", "--ignore", id], 2);
        assert_eq!(ids(&r), ["CLI001"]);
    }
    assert_eq!(
        ids(&stdin("fn x(){ 2 }", &["--ignore", "EL701"], 2)),
        ["CLI001"]
    );
}

#[test]
fn saved_exceptions_are_pinned_to_the_exact_fingerprint_and_frontend() {
    let tmp = project(&[(
        "src/lib.emel",
        "fn ship() { todo() }\nfn next() { todo() }\n",
    )]);
    let root = tmp.path();
    let b = root.join("findings.json");
    let name = b.to_str().unwrap();
    let c = root.join("policy.toml");
    let cfg = c.to_str().unwrap();
    let original = path(root, &["--write-baseline", name], 1);
    let rev = original["emela_revision"].as_str().unwrap();
    let entries: Value = serde_json::from_slice(&fs::read(&b).unwrap()).unwrap();
    let first = approved_baseline(&entries["entries"][0], rev);
    fs::write(&c, &first).unwrap();
    let args = [
        "--config",
        cfg,
        "--baseline",
        name,
        "--new-only",
        "--audit-suppressions",
    ];
    let r = path(root, &args, 0);
    assert_eq!(ids(&r), ["EL701"]);
    assert_eq!(r["comparison"]["suppressed"], 2);
    assert_eq!(r["audit"]["suppressed"], 2);
    assert_eq!(r["audit"]["entries"].as_array().unwrap().len(), 2);
    let other = format!(
        "{first}{}",
        approved_baseline(&entries["entries"][1], &"a".repeat(40))
    );
    fs::write(&c, &other).unwrap();
    let r = path(root, &args, 0);
    assert_eq!(ids(&r), ["EL701"]);
    assert!(
        r["audit"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["status"] == "unassessed")
    );
    fs::write(
        &c,
        format!("{first}{}", approved_baseline(&entries["entries"][1], rev)),
    )
    .unwrap();
    let r = path(root, &args, 0);
    assert!(ids(&r).is_empty());
    fs::write(
        root.join("src/lib.emel"),
        "fn ship() { todo() }\nfn next() { 1 }\n",
    )
    .unwrap();
    let r = path(root, &args, 0);
    assert_eq!(ids(&r), ["EL704"]);
    assert_eq!(r["comparison"]["resolved"], 1);
}

#[test]
fn audit_rules_never_enter_saved_baselines_in_either_direction() {
    let tmp = project(&[("src/lib.emel", "fn f(){ todo() }"), ("policy.toml", BAD)]);
    let b = tmp.path().join("base.json");
    let name = b.to_str().unwrap();
    let c = tmp.path().join("policy.toml");
    let r = path(
        tmp.path(),
        &["--config", c.to_str().unwrap(), "--write-baseline", name],
        1,
    );
    assert!(ids(&r).contains(&"EL702"));
    let mut contents: Value = serde_json::from_slice(&fs::read(&b).unwrap()).unwrap();
    assert_eq!(contents["entries"].as_array().unwrap().len(), 1);
    assert_eq!(contents["entries"][0]["id"], "EL001");
    let after = path(
        tmp.path(),
        &[
            "--baseline",
            name,
            "--new-only",
            "--audit-suppressions",
            "--only",
            "EL001",
        ],
        0,
    );
    assert_eq!(ids(&after), ["EL701"]);
    assert_eq!(after["audit"]["entries"][0]["via"], "baseline");
    for id in ["EL701", "EL702", "EL703", "EL704"] {
        contents["entries"][0]["id"] = json!(id);
        fs::write(&b, contents.to_string()).unwrap();
        let r = path(tmp.path(), &["--baseline", name, "--new-only"], 2);
        assert!(ids(&r).contains(&"BASE001"));
    }
}

#[test]
fn invalid_scopes_dates_unknown_ids_and_duplicates_fail_closed() {
    let tmp = project(&[("src/lib.emel", "fn x(){ 1 }")]);
    let policy = tmp.path().join("p.toml");
    for bad in [
        VALID.replace("src/lib.emel", "../path"),
        VALID.replace("src/lib.emel", "src/"),
        VALID.replace("src/lib.emel", "*"),
        VALID.replace("2099-12-31", "2030-02-29"),
        VALID.replace("2099-12-31", "2030-01-01T00:00:00Z"),
        VALID.replace("EL001", "EL900"),
        VALID.replace("EL001", "EL704"),
        VALID.replace("ignore", "baseline"),
        VALID.replace("max_count = 2", "max_count = 0"),
        format!("{VALID}\n{VALID}"),
        format!("{VALID}\nemela_revision='abc'"),
    ] {
        fs::write(&policy, bad).unwrap();
        assert_eq!(
            ids(&path(
                tmp.path(),
                &["--config", policy.to_str().unwrap()],
                2
            )),
            ["CONFIG001"]
        );
    }
    fs::write(&policy, VALID.replace("src/lib.emel", "src/other.emel")).unwrap();
    let r = path(tmp.path(), &["--config", policy.to_str().unwrap()], 0);
    assert_eq!(r["audit"]["entries"][0]["status"], "unassessed");
    assert_eq!(ids(&r).len(), 0);
}
