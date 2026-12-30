//! Integration uses the pinned driver, never an executable from the project.
mod common;
use common::*;
use serde_json::{Value, json};
use std::{fs, path::Path};

const NEXT: bool = !cfg!(feature = "emela-0-29");

#[test]
fn official_warnings_and_optional_el_checks_have_independent_gates() {
    let root = Path::new("cases/integration/official");
    let before = snapshots(root);
    let ordinary = path(root, &["--review"], 0);
    assert_eq!(ids(&ordinary), ["EL601"]);
    assert_eq!(
        ordinary["official"],
        json!({"mode":"off","ran":false,"deny":false})
    );
    for review in [false, true] {
        for deny in [false, true] {
            let mut args = vec![if review { "--deny-review" } else { "--review" }];
            args.push(if deny {
                "--deny-official"
            } else {
                "--official"
            });
            let r = path(root, &args, i32::from(review || (deny && NEXT)));
            assert_eq!(r["official"]["mode"], if NEXT { "lint" } else { "check" });
            assert_eq!(r["official"]["ran"], true);
            assert_eq!(r["official"]["deny"], deny);
            assert_eq!(r["compiler_warnings"], usize::from(NEXT));
            assert_eq!(r["summary"]["errors"], 0);
            assert_eq!(r["summary"]["review"], 1);
            for d in r["diagnostics"].as_array().unwrap() {
                if d["id"] == "W3003" {
                    assert_eq!(r["official"]["mode"], "lint");
                    assert_eq!(d["blocking"], deny);
                    assert_eq!(d["source"], "emela");
                    assert_eq!(d["level"], "warning");
                    assert_eq!(d["location"]["path"], "src/lib.emel");
                    assert_eq!(d["location"]["start"]["line"], 1);
                    assert!(!d["hint"].as_str().unwrap().contains("compiler error"));
                } else {
                    assert_eq!(d["id"], "EL601");
                    assert_eq!(d["blocking"], review);
                }
            }
            assert_eq!(r["summary"]["total"], 1 + usize::from(NEXT));
        }
    }
    assert_eq!(before, snapshots(root));
    assert!(
        ids(&path(
            Path::new("cases/integration/clean"),
            &["--deny-review", "--deny-official"],
            0
        ))
        .is_empty()
    );
}

#[test]
fn manifest_warnings_survive_ignore_only_baseline_and_output_limits() {
    let tmp = project(&[
        ("Pome.toml", "[pome]\nlicense = \"MIT OR\"\n"),
        ("src/lib.emel", "fn f() { todo() }"),
    ]);
    let root = tmp.path();
    let b = root.join("findings.json");
    let file = b.to_str().unwrap();
    let d = path(root, &[], 1);
    assert_eq!(d["compiler_warnings"], 1);
    assert_eq!(ids(&d), ["EL001"]);
    let r = path(root, &["--official", "--write-baseline", file], 1);
    assert_eq!(ids(&r), ["W2303", "EL001"]);
    let data: Value = serde_json::from_slice(&fs::read(&b).unwrap()).unwrap();
    assert_eq!(data["entries"].as_array().unwrap().len(), 1);
    assert_eq!(data["entries"][0]["id"], "EL001");
    for args in [
        &["--deny-official", "--baseline", file, "--new-only"][..],
        &["--deny-official", "--ignore", "EL001"],
        &["--deny-official", "--only", "EL103"],
    ] {
        let r = path(root, args, 1);
        assert_eq!(ids(&r), ["W2303"]);
        assert_eq!(r["diagnostics"][0]["blocking"], true);
        assert_eq!(r["diagnostics"][0]["source"], "emela");
        assert_eq!(r["diagnostics"][0]["location"]["path"], "Pome.toml");
    }
    let r = path(root, &["--deny-official", "--limit", "1"], 1);
    assert_eq!(r["summary"]["blocking"], 2);
    assert_eq!(r["summary"]["omitted"], 1);
    let text = cmd().arg(root).arg("--official").output().unwrap();
    let s = String::from_utf8(text.stdout).unwrap();
    assert!(s.contains("warning[W2303]") && !s.contains("compiler warning(s) omitted"));
}

#[test]
fn invalid_target_skips_lints_and_errors_always_win() {
    let tmp = project(&[
        ("Pome.toml", "[build]\ntarget = \"unknown\"\n"),
        ("src/lib.emel", "pub fn price() { 7 }"),
    ]);
    let bad = path(tmp.path(), &["--official", "--deny-review"], 2);
    assert_eq!(ids(&bad), ["E2302"]);
    let invalid = stdin(
        "pub fn price() { 7 }\nfn f() { missing() }",
        &["--deny-official", "--only", "EL601"],
        2,
    );
    assert_eq!(ids(&invalid), ["E2101"]);
    let r = stdin("pub fn price() { 7 }", &["--official", "--list-rules"], 2);
    assert_eq!(ids(&r), ["CLI001"]);
    assert_eq!(r["official"]["ran"], false);
}

#[test]
fn sarif_carries_the_invocation_mode_and_compiler_locations() {
    let tmp = project(&[
        ("Pome.toml", "[pome]\nlicense = 9\n"),
        ("src/lib.emel", "fn price() { 8 }"),
    ]);
    let out = cmd()
        .args(["--sarif", "--official"])
        .arg(tmp.path())
        .output()
        .unwrap();
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let run = &v["runs"][0];
    assert_eq!(run["properties"]["official"]["ran"], true);
    assert_eq!(run["invocations"][0]["executionSuccessful"], true);
    assert_eq!(run["results"][0]["properties"]["source"], "emela");
    assert_eq!(run["results"][0]["ruleId"], "W2303");
    assert_eq!(run["results"][0]["level"], "warning");
    assert_eq!(
        run["results"][0]["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
        "Pome.toml"
    );
}

#[test]
fn fixes_only_touch_verified_el_edits_even_with_official_enabled() {
    let tmp = project(&[(
        "src/lib.emel",
        "pub fn ready(b: Bool) { if b { True } else { False } }\n",
    )]);
    let file = tmp.path().join("src/lib.emel");
    let r = path(tmp.path(), &["--deny-official", "--fix"], i32::from(NEXT));
    assert_eq!(r["fixes"]["changes"], 1);
    assert_eq!(r["compiler_warnings"], usize::from(NEXT));
    assert_eq!(
        fs::read_to_string(file).unwrap(),
        "pub fn ready(b: Bool) { b }\n"
    );
    assert_eq!(r["fixes"]["applied"], true);
}
