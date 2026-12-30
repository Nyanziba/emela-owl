//! Explicit, verified, single-project edits. The driver sees proposed source
//! through the same in-memory overlay as the editor. No temp file is created
//! until the entire proposal has been checked.
use crate::{
    Args, Rule, baseline, inspect, output,
    report::{Finding, Report},
};
use emela_driver::{FileSystem, OsFs};
use emela_lsp::Overlay;
use serde::Serialize;
use similar::TextDiff;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub struct Edit {
    pub rule: Rule,
    pub path: PathBuf,
    pub start: usize,
    pub end: usize,
    pub replacement: String,
}

#[derive(Default)]
pub struct Plan {
    pub edits: Vec<Edit>,
    pub signatures: Vec<String>,
    pub sources: BTreeMap<PathBuf, String>,
    pub warnings: BTreeMap<(Option<String>, &'static str, String), usize>,
}

#[derive(Default, Serialize)]
pub struct Changes {
    applied: bool,
    changes: usize,
    before: usize,
    after: usize,
    files: Vec<String>,
    written: Vec<String>,
    patch: String,
}

impl Changes {
    pub fn write(&self, out: &mut impl Write) -> io::Result<()> {
        writeln!(
            out,
            "{} verified edit(s) in {} file(s), {} -> {} diagnostic(s), {} written",
            self.changes,
            self.files.len(),
            self.before,
            self.after,
            self.written.len()
        )?;
        if !self.patch.is_empty() {
            for line in self.patch.lines() {
                for ch in line.chars() {
                    if ch.is_control() && ch != '\t' {
                        write!(out, "{}", ch.escape_default())?
                    } else {
                        write!(out, "{ch}")?
                    }
                }
                writeln!(out)?;
            }
        }
        if !self.applied && !self.written.is_empty() {
            writeln!(out, "Partially applied to {:?}", self.written)?;
        }
        Ok(())
    }
}

fn checked_path(path: &Path) -> Result<(), String> {
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    for p in path.ancestors() {
        #[cfg(target_os = "macos")]
        if ["/tmp", "/var", "/etc"].iter().any(|s| {
            p == Path::new(s)
                && p.canonicalize()
                    .is_ok_and(|abs| abs == PathBuf::from(format!("/private{s}")))
        }) {
            continue;
        }
        if p.is_symlink() {
            return Err(format!(
                "refusing to edit through a symbolic link at {}",
                p.display()
            ));
        }
    }
    Ok(())
}

fn relative<'a>(base: &Path, path: &'a Path) -> Result<&'a str, String> {
    let Some(name) = path.strip_prefix(base).ok().and_then(Path::to_str) else {
        return Err(format!("{} is not a project source", path.display()));
    };
    if name.chars().any(char::is_control)
        || Path::new(name)
            .components()
            .any(|p| !matches!(p, std::path::Component::Normal(_)))
    {
        return Err(format!("unsupported source path {name:?}"));
    }
    Ok(name)
}

type Sources = BTreeMap<PathBuf, String>;

fn propose(before: &Report, changes: &mut Changes) -> Result<Sources, String> {
    let plan = before.inputs.plan.as_ref().unwrap();
    let mut groups = BTreeMap::<&Path, Vec<&Edit>>::new();
    for edit in &plan.edits {
        groups.entry(&edit.path).or_default().push(edit);
    }
    let mut updates = Sources::new();
    for (path, mut edits) in groups {
        checked_path(path)?;
        let name = relative(&before.inputs.base, path)?.replace('\\', "/");
        let source = plan
            .sources
            .get(path)
            .ok_or("edit outside checked modules")?;
        output::check(path, source.as_bytes()).map_err(|e| format!("{name}: {e}"))?;
        edits.sort_by_key(|e| e.start);
        let mut end = source.len();
        let mut new = source.clone();
        for edit in edits.into_iter().rev() {
            if edit.end > end
                || edit.end <= edit.start
                || source.get(edit.start..edit.end).is_none()
            {
                return Err(format!("invalid or overlapping edits in {name}"));
            }
            new.replace_range(edit.start..edit.end, &edit.replacement);
            end = edit.start;
        }
        let patch = TextDiff::from_lines(source.as_str(), new.as_str())
            .unified_diff()
            .header(&format!("a/{name}"), &format!("b/{name}"))
            .to_string();
        changes.files.push(name);
        changes.patch.push_str(&patch);
        updates.insert(path.to_owned(), new);
    }
    Ok(updates)
}

pub(crate) fn verify(before: &Report, after: &Report, updates: &Sources) -> Result<(), String> {
    if !before.complete
        || !after.complete
        || before.inputs.base != after.inputs.base
        || before.files != after.files
        || before.active_rules != after.active_rules
        || before.inputs.manifest != after.inputs.manifest
    {
        return Err("the edited project could not be verified with the same inputs".into());
    }
    let (Some(was), Some(now)) = (&before.inputs.plan, &after.inputs.plan) else {
        return Err("missing type information".into());
    };
    if was.sources.len() != now.sources.len()
        || was.sources.iter().any(|(path, source)| {
            now.sources.get(path) != Some(updates.get(path).unwrap_or(source))
        })
    {
        return Err("the checked source set changed".into());
    }
    if was.signatures != now.signatures {
        return Err("a checked signature changed".into());
    }
    if now
        .warnings
        .iter()
        .any(|(w, &n)| n > was.warnings.get(w).copied().unwrap_or_default())
    {
        return Err("the edit introduced a compiler warning".into());
    }
    let old = baseline::counts(before);
    if let Some(((rule, _), _)) = baseline::counts(after)
        .iter()
        .find(|(k, n)| **n > old.get(*k).copied().unwrap_or_default())
    {
        return Err(format!(
            "the edit would introduce or change a {} finding",
            rule.describe().id
        ));
    }
    if after
        .skipped
        .iter()
        .any(|(id, &n)| n > before.skipped.get(id).copied().unwrap_or_default())
    {
        return Err("fewer functions could be inspected after editing".into());
    }
    Ok(())
}

fn all_rules(args: &Args, experimental: &[String], fs: &dyn FileSystem) -> Report {
    let mut all = args.clone();
    all.only.clear();
    all.ignore.clear();
    inspect(&mut all, experimental, fs)
}

fn prepare(
    args: &Args,
    experimental: &[String],
    before: &Report,
    changes: &mut Changes,
) -> Result<(Sources, Report), String> {
    let updates = propose(before, changes)?;
    let mut overlay = Overlay::new(OsFs);
    for (path, new) in &updates {
        overlay.set(path.clone(), new.clone());
    }
    let after = inspect(&mut args.clone(), experimental, &overlay);
    verify(before, &after, &updates)?;
    if !args.only.is_empty() || !args.ignore.is_empty() {
        // A narrow edit selection must not hide new findings in other rules.
        verify(
            &all_rules(args, experimental, &OsFs),
            &all_rules(args, experimental, &overlay),
            &updates,
        )?;
    }
    let plan = before.inputs.plan.as_ref().unwrap();
    if !after.inputs.plan.as_ref().unwrap().edits.is_empty() {
        return Err("a second run would make additional edits".into());
    }
    let mut remaining = BTreeMap::new();
    for d in &before.diagnostics {
        *remaining.entry(d.id).or_insert(0isize) += 1;
    }
    for edit in &plan.edits {
        *remaining.entry(edit.rule.describe().id).or_default() -= 1;
    }
    for d in &after.diagnostics {
        *remaining.entry(d.id).or_default() -= 1;
    }
    if remaining.values().any(|&n| n < 0) {
        return Err("not all targeted findings were removed".into());
    }
    changes.after = after.diagnostics.len();
    Ok((updates, after))
}

fn apply(plan: &Plan, updates: &Sources, changes: &mut Changes) -> Result<(), String> {
    let mut staged = Vec::new();
    for (path, new) in updates {
        checked_path(path)?;
        staged.push(output::stage(path, new.as_bytes()).map_err(|e| e.to_string())?);
    }
    // Preflight the full set again before the first replacement.
    for (path, source) in &plan.sources {
        if fs::read(path).map_err(|e| e.to_string())? != source.as_bytes() {
            return Err(format!("{} changed during inspection", path.display()));
        }
        if updates.contains_key(path) {
            output::check(path, source.as_bytes()).map_err(|e| e.to_string())?;
        }
    }
    for ((path, tmp), name) in updates.keys().zip(staged).zip(&changes.files) {
        checked_path(path)?;
        output::replace(path, plan.sources[path].as_bytes(), tmp)
            .map_err(|e| format!("{name}: {e}"))?;
        changes.written.push(name.clone());
    }
    changes.applied = true;
    Ok(())
}

fn error(why: String) -> Finding {
    Finding::error(
        "FIX001",
        format!("Cannot apply the proposed edits: {why}"),
        "Review the sources and retry --fix-dry-run. Check the list of written files if interrupted.",
    )
}

pub fn process(args: &Args, experimental: &[String], report: &mut Report) {
    if let Some(path) = &args.path
        && let Err(e) = checked_path(path)
    {
        report.fail(error(e));
        return;
    }
    let edits = report.inputs.plan.as_ref().unwrap().edits.len();
    let before = report.diagnostics.len();
    let mut changes = Changes {
        changes: edits,
        before,
        after: before,
        ..Changes::default()
    };
    if edits != 0 {
        let (updates, after) = match prepare(args, experimental, report, &mut changes) {
            Ok(v) => v,
            Err(e) => {
                report.fail(error(e));
                return;
            }
        };
        if args.fix {
            if let Err(e) = apply(report.inputs.plan.as_ref().unwrap(), &updates, &mut changes) {
                report.fail(error(e));
            } else {
                *report = after;
            }
        }
    }
    report.fixes = Some(changes);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concurrent_edit_aborts_before_even_the_first_write() {
        let dir = tempfile::tempdir().unwrap();
        let mut plan = Plan::default();
        let mut updates = Sources::new();
        let mut changes = Changes::default();
        for f in ["alpha.emel", "beta.emel"] {
            let path = dir.path().join(f);
            fs::write(&path, "original").unwrap();
            plan.sources.insert(path.clone(), "original".into());
            updates.insert(path, "proposed".into());
            changes.files.push(f.into());
        }
        fs::write(dir.path().join("beta.emel"), "user change").unwrap();
        assert!(apply(&plan, &updates, &mut changes).is_err());
        assert!(changes.written.is_empty());
        assert_eq!(
            fs::read_to_string(dir.path().join("alpha.emel")).unwrap(),
            "original"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("beta.emel")).unwrap(),
            "user change"
        );
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}
