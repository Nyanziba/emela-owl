//! A read-only project view at a unique merge base. Use Git's object database
//! (including worktrees and packed refs), never checkout, filters or the index.
use emela_driver::{FileSystem, OsFs};
use emela_resolve::{DirEntry, SourceFs};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ffi::OsString,
    io::{self, BufRead, BufReader, Read, Write},
    path::{Component, Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
};

fn git(dir: &Path) -> Command {
    let mut cmd = Command::new("git");
    // In particular do not inherit a surrounding build's selected repository,
    // object database, config overrides or trace destinations.
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            cmd.env_remove(key);
        }
    }
    cmd.current_dir(dir)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .args([
            "--no-pager",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "maintenance.auto=false",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

fn query(dir: &Path, args: &[&str], reason: &str) -> io::Result<Vec<u8>> {
    let output = git(dir)
        .args(args)
        .output()
        .map_err(|e| io::Error::other(format!("Cannot run Git: {e}")))?;
    if !output.status.success() {
        return Err(io::Error::other(reason.to_owned()));
    }
    Ok(output.stdout)
}

fn valid_oid(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn oid(dir: &Path, args: &[&str], reason: &str) -> io::Result<String> {
    let data = query(dir, args, reason)?;
    let value = String::from_utf8_lossy(&data);
    let value = value.trim();
    if !valid_oid(value) {
        return Err(io::Error::other(reason.to_owned()));
    }
    Ok(value.to_owned())
}

#[cfg(unix)]
fn os(bytes: &[u8]) -> io::Result<OsString> {
    use std::os::unix::ffi::OsStrExt;
    Ok(std::ffi::OsStr::from_bytes(bytes).to_os_string())
}
#[cfg(not(unix))]
fn os(bytes: &[u8]) -> io::Result<OsString> {
    std::str::from_utf8(bytes)
        .map(OsString::from)
        .map_err(io::Error::other)
}

/// Feed only verified object IDs. One subprocess for the whole comparison,
/// and no unrelated blobs read even in a large monorepo.
struct Blobs {
    child: Child,
    output: BufReader<ChildStdout>,
}

impl Blobs {
    fn new(root: &Path) -> io::Result<Self> {
        let mut child = git(root)
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let output = BufReader::new(child.stdout.take().unwrap());
        Ok(Self { child, output })
    }

    fn bytes(&mut self, id: &str) -> io::Result<Vec<u8>> {
        writeln!(self.child.stdin.as_mut().unwrap(), "{id}")?;
        let mut header = String::new();
        self.output.read_line(&mut header)?;
        let size = header
            .strip_prefix(&format!("{id} blob "))
            .and_then(|n| n.trim_end().parse::<u64>().ok())
            .ok_or_else(|| io::Error::other("The requested Git blob is unavailable locally."))?;
        let mut bytes = Vec::new();
        let n = self.output.by_ref().take(size).read_to_end(&mut bytes)?;
        let mut end = [0];
        self.output.read_exact(&mut end)?;
        if n as u64 != size || end != [b'\n'] {
            return Err(io::Error::other("Incomplete Git blob."));
        }
        Ok(bytes)
    }

    fn text(&mut self, id: &str) -> io::Result<String> {
        let bytes = self.bytes(id)?;
        if bytes.starts_with(b"version https://git-lfs.github.com/spec/v1") {
            return Err(io::Error::other("Baseline source is a Git LFS pointer."));
        }
        String::from_utf8(bytes).map_err(io::Error::other)
    }
}

impl Drop for Blobs {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        // Close the read end too if an invalid batch was interrupted.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

enum Entry {
    Blob(String),
    Directory,
    Unsupported,
}

pub struct Revision {
    root: PathBuf,
    pub commit: String,
    pub is_head: bool,
    entries: BTreeMap<PathBuf, Entry>,
    blobs: RefCell<Blobs>,
    pub external: Cell<bool>,
}

impl Revision {
    pub fn open(base: &Path, reference: &str) -> io::Result<Self> {
        if reference.is_empty()
            || reference.starts_with('-')
            || reference.contains([':', '{', '}'])
            || reference
                .chars()
                .any(|c| c.is_control() || c.is_whitespace())
        {
            return Err(io::Error::other("Use a local ref name or commit ID."));
        }
        let output = query(
            base,
            &["rev-parse", "--show-toplevel"],
            "The input is not in a Git working tree.",
        )?;
        let root =
            PathBuf::from(os(output.strip_suffix(b"\n").unwrap_or(&output))?).canonicalize()?;
        if !base.starts_with(&root) {
            return Err(io::Error::other("Git root does not contain the project."));
        }
        let target = oid(
            &root,
            &[
                "rev-parse",
                "--verify",
                "--end-of-options",
                &format!("{reference}^{{commit}}"),
            ],
            "Cannot resolve the requested local Git commit.",
        )?;
        let head = oid(
            &root,
            &["rev-parse", "--verify", "HEAD^{commit}"],
            "Cannot resolve HEAD.",
        )?;
        let commit = oid(
            &root,
            &["merge-base", "--all", &target, &head],
            "Cannot determine a unique merge base. Check HEAD and the available local history.",
        )?;
        let tree = query(
            &root,
            &["ls-tree", "-r", "-t", "-z", "--full-tree", &commit],
            "Cannot read the local baseline tree.",
        )?;
        let mut entries = BTreeMap::from([(root.clone(), Entry::Directory)]);
        for row in tree.split(|&b| b == 0).filter(|line| !line.is_empty()) {
            let invalid = || io::Error::other("Invalid Git tree entry.");
            let i = row.iter().position(|&b| b == b'\t').ok_or_else(invalid)?;
            let info = std::str::from_utf8(&row[..i]).map_err(io::Error::other)?;
            let (mode, id) = info.rsplit_once(' ').ok_or_else(invalid)?;
            let path = PathBuf::from(os(&row[i + 1..])?);
            if !valid_oid(id)
                || path
                    .components()
                    .any(|c| !matches!(c, Component::Normal(_)))
            {
                return Err(invalid());
            }
            let entry = match mode {
                "040000 tree" => Entry::Directory,
                "100644 blob" | "100755 blob" => Entry::Blob(id.to_owned()),
                // A symlink or gitlink is never allowed to resolve to today's source.
                _ => Entry::Unsupported,
            };
            entries.insert(root.join(path), entry);
        }
        Ok(Self {
            blobs: RefCell::new(Blobs::new(&root)?),
            root,
            is_head: head == commit,
            commit,
            entries,
            external: Cell::new(false),
        })
    }

    /// Collapse relative [replace] paths lexically, including paths deleted
    /// from the current checkout. Canonicalizing those on disk is incorrect.
    fn clean(&self, path: &Path) -> PathBuf {
        let mut out = PathBuf::new();
        for c in path.components() {
            match c {
                Component::CurDir => {}
                Component::ParentDir => {
                    out.pop();
                }
                _ => out.push(c.as_os_str()),
            }
        }
        out
    }

    fn outside(&self, p: &Path) -> bool {
        // Project discovery probes the parents of standalone source files.
        // Never allow today's ancestor Pome.toml to change a historical root.
        !p.starts_with(&self.root)
            && !p
                .parent()
                .is_some_and(|dir| self.root.starts_with(dir) && p.ends_with("Pome.toml"))
    }
}

impl SourceFs for Revision {
    fn read_dir(&self, dir: &Path) -> io::Result<Vec<DirEntry>> {
        let dir = self.clean(dir);
        if self.outside(&dir) {
            self.external.set(true);
            return OsFs.read_dir(&dir);
        }
        if !matches!(self.entries.get(&dir), Some(Entry::Directory)) {
            return Err(io::Error::other(
                "Missing directory or unsupported baseline submodule or symlink.",
            ));
        }
        let mut entries = Vec::new();
        for (p, entry) in self
            .entries
            .range(dir.clone()..)
            .take_while(|(p, _)| p.starts_with(&dir))
        {
            if p.parent() != Some(dir.as_path()) {
                continue;
            }
            if matches!(entry, Entry::Unsupported) {
                return Err(io::Error::other(
                    "Baseline source tree contains a symlink or submodule.",
                ));
            }
            entries.push(DirEntry {
                name: p.file_name().unwrap().to_owned(),
                is_dir: matches!(entry, Entry::Directory),
            });
        }
        Ok(entries)
    }
}

impl FileSystem for Revision {
    fn absolute(&self, path: &Path) -> io::Result<PathBuf> {
        let p = self.clean(path);
        if self.outside(&p) {
            self.external.set(true);
            return OsFs.absolute(&p);
        }
        if self.entries.contains_key(&p) {
            Ok(p)
        } else {
            Err(io::ErrorKind::NotFound.into())
        }
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        let p = self.clean(path);
        if self.outside(&p) {
            self.external.set(true);
            return OsFs.read_to_string(&p);
        }
        match self.entries.get(&p) {
            Some(Entry::Blob(id)) => self.blobs.borrow_mut().text(id),
            Some(_) => Err(io::Error::other("Expected a regular file in the baseline.")),
            None => Err(io::ErrorKind::NotFound.into()),
        }
    }

    fn is_file(&self, path: &Path) -> bool {
        let p = self.clean(path);
        if self.outside(&p) {
            self.external.set(true);
            return OsFs.is_file(&p);
        }
        matches!(
            self.entries.get(&p),
            Some(Entry::Blob(_) | Entry::Unsupported)
        )
    }

    fn is_dir(&self, path: &Path) -> bool {
        let p = self.clean(path);
        if self.outside(&p) {
            self.external.set(true);
            return OsFs.is_dir(&p);
        }
        matches!(
            self.entries.get(&p),
            Some(Entry::Directory | Entry::Unsupported)
        )
    }
}

// Only used by the explicit scope policy. A diff against the index might run
// clean filters, so ask for names only and compare raw file contents ourselves.
impl Revision {
    pub fn contains(&self, path: &Path) -> bool {
        path.starts_with(&self.root)
    }

    pub fn outside_scope(
        &self,
        base: &Path,
        policy: &crate::config::Config,
    ) -> io::Result<Vec<(String, bool)>> {
        let names = query(
            base,
            &[
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
                "--",
                ".",
            ],
            "Cannot list project files.",
        )?;
        let mut files: std::collections::BTreeSet<_> = self
            .entries
            .iter()
            .filter(|(p, e)| p.starts_with(base) && !matches!(e, Entry::Directory))
            .map(|(p, _)| p.clone())
            .collect();
        for name in names.split(|&b| b == 0).filter(|v| !v.is_empty()) {
            let p = PathBuf::from(os(name)?);
            if p.components().any(|c| !matches!(c, Component::Normal(_))) {
                return Err(io::Error::other("Invalid path from ls-files."));
            }
            files.insert(base.join(p));
        }
        let mut out = Vec::new();
        for p in files {
            let rel = p.strip_prefix(base).map_err(io::Error::other)?;
            let display = rel
                .to_str()
                .ok_or_else(|| io::Error::other("Project path is not UTF-8."))?
                .replace(std::path::MAIN_SEPARATOR, "/");
            if policy.permits(&display) {
                continue;
            }
            let old = self.entries.get(&p);
            let mut node = base.to_path_buf();
            let mut exists = true;
            for part in rel.components() {
                node.push(part);
                match std::fs::symlink_metadata(&node) {
                    Ok(m) if m.file_type().is_symlink() => {
                        return Err(io::Error::other(format!(
                            "Cannot compare symlink {display}"
                        )));
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        exists = false;
                        break;
                    }
                    Err(e) => return Err(e),
                    _ => {}
                }
            }
            let changed = match (old, exists) {
                (None, false) => false,
                (Some(Entry::Blob(oid)), true) => {
                    if !p.is_file() {
                        return Err(io::Error::other(format!(
                            "Cannot compare non-file {display}"
                        )));
                    }
                    let before = self.blobs.borrow_mut().bytes(oid)?;
                    let now = std::fs::read(&p)?;
                    before != now
                        && (before.contains(&0)
                            || now.contains(&0)
                            || !without_crlf(&before).eq(without_crlf(&now)))
                }
                (Some(Entry::Unsupported), _) => {
                    return Err(io::Error::other(format!(
                        "Unsupported file at merge base: {display}"
                    )));
                }
                _ => true,
            };
            if changed {
                out.push((display, exists));
            }
        }
        Ok(out)
    }
}
fn without_crlf(bytes: &[u8]) -> impl Iterator<Item = u8> + '_ {
    bytes
        .iter()
        .enumerate()
        .filter_map(|(i, &b)| (b != b'\r' || bytes.get(i + 1) != Some(&b'\n')).then_some(b))
}
