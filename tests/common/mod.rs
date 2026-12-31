#![allow(dead_code)]
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

pub fn cmd() -> Command {
    executable(env!("CARGO_BIN_EXE_emela-owl"))
}

pub fn legacy_cmd() -> Command {
    executable(env!("CARGO_BIN_EXE_emela-lint"))
}

fn executable(path: &str) -> Command {
    let mut cmd = Command::new(path);
    cmd.env_remove("EMELA_LIB_DIR")
        .env_remove("EMELA_POMEPRIVATE");
    cmd
}

pub fn run(cmd: &mut Command, input: &[u8]) -> Output {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

pub fn json(output: Output, expected: i32) -> Value {
    assert_eq!(output.status.code(), Some(expected), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let report: Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|e| panic!("{e}: {output:?}"));
    assert_eq!(report["schema_version"], 3);
    assert_eq!(report["tool_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        report["emela_revision"],
        if cfg!(feature = "emela-0-29") {
            "6368ef09328cc3ebc7cb4a86939706775e00f9fc"
        } else {
            "3d7eee3ac63d50dbd083239ddead5fd4cc35393a"
        }
    );
    assert_eq!(report["exit_code"], expected);
    assert_eq!(report["complete"], expected != 2);
    report
}

pub fn stdin(source: &str, flags: &[&str], expected: i32) -> Value {
    json(
        run(cmd().args(["--json", "-"]).args(flags), source.as_bytes()),
        expected,
    )
}

pub fn ids(report: &Value) -> Vec<&str> {
    report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["id"].as_str().unwrap())
        .collect()
}

pub fn project(files: &[(&str, &str)]) -> TempDir {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::write(root.join("Pome.toml"), "").unwrap();
    for (name, text) in files {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    temp
}

pub fn path(root: &Path, args: &[&str], code: i32) -> Value {
    json(
        cmd().arg(root).arg("--json").args(args).output().unwrap(),
        code,
    )
}

pub fn location(report: &Value, index: usize) -> &Value {
    &report["diagnostics"][index]["location"]
}

pub fn snapshots(dir: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut files = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(snapshots(&path));
        } else {
            files.insert(path.clone(), std::fs::read(path).unwrap());
        }
    }
    files
}
