//! The transition should not change machine reports, gating, or saved findings.
mod common;
use common::*;
use serde_json::Value;
use std::fs;

const SAMPLE: &[u8] = b"fn pending() { todo() }\n";

#[test]
fn cli_prefixes_are_usable_for_existing_version_probes() {
    for (mut cli, name) in [(cmd(), "emela-owl"), (legacy_cmd(), "emela-lint")] {
        let output = cli.arg("--version").output().unwrap();
        assert!(output.status.success() && output.stderr.is_empty());
        let expected = format!("{name} {} (Emela ", env!("CARGO_PKG_VERSION"));
        assert!(
            String::from_utf8(output.stdout)
                .unwrap()
                .starts_with(&expected)
        );
    }
    let help = cmd().arg("--help").output().unwrap();
    assert!(help.status.success() && help.stderr.is_empty());
    let help = String::from_utf8(help.stdout).unwrap();
    assert!(help.contains("Emela Owl") && help.contains("emela-owl --review"));
    assert!(!help.contains("emela-lint --"));
}

#[test]
fn both_names_produce_the_same_json_sarif_and_exit_status() {
    for (source, code) in [
        (SAMPLE, 1),
        (b"fn clean() { 1 }", 0),
        (b"fn bad() -> Int { False }", 2),
    ] {
        for format in ["--json", "--sarif"] {
            let flags = [format, "--review", "--official", "-"];
            let current = run(cmd().args(flags), source);
            let old = run(legacy_cmd().args(flags), source);
            assert_eq!(current.status.code(), Some(code));
            assert_eq!(current.status.code(), old.status.code());
            assert!(current.stderr.is_empty() && old.stderr.is_empty());
            let a: Value = serde_json::from_slice(&current.stdout).unwrap();
            let b: Value = serde_json::from_slice(&old.stdout).unwrap();
            assert_eq!(a, b);
            if format == "--sarif" {
                let driver = &a["runs"][0]["tool"]["driver"];
                assert_eq!(driver["name"], "emela-lint");
                assert_eq!(driver["fullName"], "Emela Owl");
            } else if code == 1 {
                assert_eq!(a["diagnostics"][0]["source"], "emela-lint");
            }
        }
    }
}

#[test]
fn baselines_work_in_both_directions_across_the_rename() {
    for (mut save, mut check) in [(legacy_cmd(), cmd()), (cmd(), legacy_cmd())] {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("既存 baseline.json");
        let stored = json(
            run(
                save.args(["--json", "-", "--write-baseline"]).arg(&file),
                SAMPLE,
            ),
            1,
        );
        assert_eq!(ids(&stored), ["EL001"]);
        let before = fs::read(&file).unwrap();
        let result = json(
            run(
                check
                    .args(["--json", "-", "--new-only", "--baseline"])
                    .arg(&file),
                SAMPLE,
            ),
            0,
        );
        assert_eq!(result["comparison"]["suppressed"], 1);
        assert!(ids(&result).is_empty());
        assert_eq!(fs::read(&file).unwrap(), before);
    }
}
