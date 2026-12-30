//! Observe inputs, not generated files. Check the contents too: a save
//! can replace a file at the same path, size and timestamp.
use crate::{
    Args, finalize, inspect,
    report::{Finding, Report},
};
use emela_driver::OsFs;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

#[derive(PartialEq, Eq, Default)]
struct Snapshot(BTreeMap<PathBuf, Option<[u8; 32]>>, Option<String>);

impl Snapshot {
    fn file(&mut self, path: &Path) -> Option<Vec<u8>> {
        let bytes = path.is_file().then(|| fs::read(path).ok()).flatten();
        self.0.insert(
            path.to_owned(),
            bytes.as_ref().map(|b| Sha256::digest(b).into()),
        );
        bytes
    }

    fn modules(&mut self, root: PathBuf, recursive: bool) {
        let mut dirs = vec![root];
        while let Some(dir) = dirs.pop() {
            if dir.is_symlink() {
                continue;
            }
            let Ok(files) = fs::read_dir(dir) else {
                continue;
            };
            for entry in files.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if recursive {
                        dirs.push(path);
                    }
                } else if matches!(
                    path.extension().and_then(|s| s.to_str()),
                    Some("emel" | "emelx")
                ) {
                    self.file(&path);
                }
            }
        }
    }

    fn project(&mut self, root: PathBuf) {
        let mut dirs = vec![root];
        let mut seen = BTreeSet::new();
        while let Some(path) = dirs.pop() {
            let path = path.canonicalize().unwrap_or(path);
            if !seen.insert(path.clone()) {
                continue;
            }
            let raw = self.file(&path.join("Pome.toml"));
            self.file(&path.join("Pome.lock"));
            self.modules(path.join("src"), true);
            self.modules(path.join("test"), true);
            if let Some(raw) = raw
                && let Ok(text) = std::str::from_utf8(&raw)
                && let Ok(doc) = toml::from_str::<toml::Table>(text)
                && let Some(local) = doc.get("replace").and_then(toml::Value::as_table)
            {
                for entry in local.values() {
                    if let Some(name) = entry.get("path").and_then(toml::Value::as_str) {
                        let child = path.join(name);
                        if child.join("Pome.toml").is_file() {
                            dirs.push(child);
                        }
                    }
                }
            }
        }
    }

    fn read(args: &Args) -> Self {
        // An exception can expire at UTC midnight even if no file is saved.
        let mut snapshot = Self(
            BTreeMap::new(),
            (args.audit() || args.config.is_some()).then(crate::audit::today),
        );
        for file in [&args.config, &args.baseline].into_iter().flatten() {
            snapshot.file(file);
        }
        let requested = args.path.as_deref().unwrap_or(Path::new("."));
        let path = requested
            .canonicalize()
            .or_else(|_| std::path::absolute(requested))
            .unwrap_or_else(|_| requested.to_owned());
        if let Some(root) = path.ancestors().find(|p| p.join("Pome.toml").is_file()) {
            snapshot.project(root.to_owned());
        } else if path.is_dir() {
            snapshot.project(path);
        } else {
            // The official driver resolves a standalone file against the
            // modules directly beside it. A missing import may appear later.
            if let Some(dir) = path.parent() {
                snapshot.modules(dir.to_owned(), false);
            }
            if !snapshot.0.contains_key(&path) {
                snapshot.file(&path);
            }
        }
        snapshot
    }
}

pub fn run(out: &mut impl Write, args: &Args, experimental: &[String]) -> io::Result<u8> {
    if args.path.as_deref() == Some(Path::new("-"))
        || (args.new_only && args.baseline.is_none())
        || args.only.iter().any(|r| r.requires_diff())
    {
        let mut report = Report::new(args);
        report.fail(Finding::error(
            "CLI001",
            "--watch requires local sources and static rules.",
            "Specify a source file or project. With --new-only, provide --baseline.",
        ));
        report.finish(None);
        report.write(out, args.json_lines)?;
        return Ok(2);
    }
    let mut last = None;
    loop {
        let snapshot = Snapshot::read(args);
        if last.as_ref() != Some(&snapshot) {
            if last.is_some() {
                // A burst of related saves should be checked as a single project.
                thread::sleep(Duration::from_millis(100));
                if Snapshot::read(args) != snapshot {
                    continue;
                }
            }
            let mut request = args.clone();
            let mut report = inspect(&mut request, experimental, &OsFs);
            finalize(&request, &mut report);
            if !args.json_lines {
                writeln!(out, "Checking local files (--watch)")?;
            }
            report.write(out, args.json_lines)?;
            out.flush()?;
            last = Some(snapshot);
        }
        thread::sleep(Duration::from_millis(350));
    }
}
