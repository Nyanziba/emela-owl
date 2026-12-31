mod common;

use common::*;
use std::path::Path;

const MANIFEST: &str = "[pome]\nname = \"example.org/check\"\nversion = \"0.1.0\"\nemela = \"0.20.1\"\n[build]\ntarget = \"asm\"\n";
const SOURCE: &str = r#"import Std.Bytes
fn next(flag: Bool) -> Int {
  n = Bytes.byte_at(Bytes.of_u32_le_rev([42]), 0)
  if flag { n } else { n }
}

@test
fn will_fail_if_executed() {
  assert False
}
"#;

fn check(toolchain: &Path, path: &Path, flags: &[&str], expected: i32) -> serde_json::Value {
    json(
        cmd()
            .args(["--json", "--selfhost"])
            .arg(toolchain)
            .arg(path)
            .args(flags)
            .output()
            .unwrap(),
        expected,
    )
}

#[test]
fn explicit_toolchain_and_supported_checks_are_required() {
    let project = project(&[("Pome.toml", MANIFEST), ("src/main.emel", SOURCE)]);
    let root = project.path();
    assert_eq!(ids(&check(root, root, &[], 2)), ["SH001"]);
    for flags in [
        &["--only", "EL001"][..],
        &["--ignore", "EL103"],
        &["--fix"],
        &["--official"],
        &["--diff", "HEAD"],
        &["--experimental-ensure"],
    ] {
        assert_eq!(ids(&check(root, root, flags, 2)), ["CLI001"]);
    }
    let official = path(root, &[], 2);
    assert!(official.get("selfhost").is_none());
    assert!(ids(&official).contains(&"E2302"));
}

// Requires an explicitly trusted local compiler. Never discover and execute
// arbitrary code from a repository while running Owl's regular test suite.
#[test]
#[ignore = "set EMELA_SELFHOST_ROOT and install Node.js to run the real compiler"]
fn selfhost_compiles_asm_with_its_library_and_reports_only_supported_rules() {
    let toolchain = std::path::PathBuf::from(std::env::var_os("EMELA_SELFHOST_ROOT").unwrap());
    let temp = project(&[("Pome.toml", MANIFEST), ("src/main.emel", SOURCE)]);
    let project = temp.path();
    let report = check(&toolchain, project, &["--review", "--complexity"], 1);
    assert_eq!(report["selfhost"]["compiler_passed"], true);
    assert_eq!(report["selfhost"]["syntax_skipped"], serde_json::json!([]));
    assert_eq!(
        report["active_rules"],
        serde_json::json!(["EL005", "EL407"])
    );
    assert!(report["unavailable_rules"]["EL001"].is_string());
    assert_eq!(report["files"], 1);
    assert_eq!(ids(&report), ["EL005"]);
    assert_eq!(report["complexity"][0]["decisions"], 1);
    assert_eq!(report["diagnostics"][0]["location"]["start"]["line"], 4);
    assert!(!project.join("target").exists());

    let lint = check(
        &toolchain,
        &project.join("Pome.toml"),
        &["--ignore", "EL005"],
        0,
    );
    assert_eq!(lint["ignored"]["EL005"], 1);
    std::fs::write(
        project.join("src/main.emel"),
        SOURCE.replace("byte_at", "does_not_exist"),
    )
    .unwrap();
    let error = check(&toolchain, project, &[], 2);
    assert_eq!(ids(&error), ["SH002"]);
    let at = &error["diagnostics"][0]["location"];
    assert_eq!(at["path"], "src/main.emel");
    assert_eq!(at["start"]["line"], 3);
    assert_eq!(at["start"]["column"], 7);
    assert!(!error["selfhost"]["compiler_passed"].as_bool().unwrap());
    assert!(
        error["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("does_not_exist")
    );
}
