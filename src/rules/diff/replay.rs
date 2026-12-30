//! Check one historical module at a time in the already checked Pome.
//! All sources, resolved dependencies, flags and the library are frozen.
//! No checkout, dependency resolution, target execution or recursive lint.
mod refs;

use super::{Context, compatibility::Change};
use crate::{
    report::{Place, Report, safe},
    rule::Rule::EL518,
};
use emela_driver::{self as driver, Analysis, FileSystem, Input, Location, MemoryFiles, Typecheck};
use emela_lsp::Overlay;
pub(super) use refs::clients;
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Write},
    path::PathBuf,
};

const MAX_REPLAYS: usize = 8;

pub(super) struct Client {
    source: String,
    refs: Vec<refs::Reference>,
}

pub(crate) struct Environment {
    files: Overlay<MemoryFiles>,
    paths: BTreeMap<String, PathBuf>,
    input: Input,
    #[cfg(not(feature = "emela-0-29"))]
    library: driver::Library,
}

impl Environment {
    pub(crate) fn freeze(
        input: &Input,
        analysis: &Analysis,
        manifest: Option<&str>,
        #[cfg(not(feature = "emela-0-29"))] library: driver::Library,
    ) -> Self {
        let mut files = Vec::new();
        let mut paths = BTreeMap::new();
        for (m, id) in analysis.files.iter() {
            if analysis.modules.is_core(m) {
                continue;
            }
            let file = &analysis.sources[*id];
            if crate::rules::project_module(analysis, m) {
                paths.insert(
                    analysis.sources.display_path(file.path()),
                    file.path().to_owned(),
                );
            }
            files.push((file.path().to_owned(), file.text().to_owned()));
        }
        if let Some(text) = manifest {
            files.push((input.base.join("Pome.toml"), text.to_owned()));
        }
        Self {
            files: Overlay::new(MemoryFiles::new(files)),
            paths,
            input: input.clone(),
            #[cfg(not(feature = "emela-0-29"))]
            library,
        }
    }

    fn check(&self) -> (Analysis, bool) {
        let frontend = Typecheck::default();
        #[cfg(not(feature = "emela-0-29"))]
        let frontend = frontend.with_library(&self.library);
        let mut frontend = frontend;
        let (analysis, program) = driver::check(&self.files, &self.input, &mut frontend);
        (analysis, program.is_some())
    }
}

#[derive(Serialize, Default)]
pub(crate) struct Coverage {
    limit: usize,
    candidates: usize,
    unchanged: usize,
    replayed: usize,
    failed: usize,
    unassessed: usize,
    details: BTreeMap<String, &'static str>,
}

impl Coverage {
    fn skip(&mut self, path: String, reason: &'static str) {
        self.unassessed += 1;
        self.details.insert(path, reason);
    }

    pub(crate) fn write(&self, out: &mut impl Write) -> io::Result<()> {
        writeln!(
            out,
            "EL518 previous clients — {} candidate file(s), {} unchanged, {} replayed (limit {}), {} with matching errors, {} unassessed",
            self.candidates,
            self.unchanged,
            self.replayed,
            self.limit,
            self.failed,
            self.unassessed
        )?;
        for (path, reason) in &self.details {
            writeln!(out, "  {} — {reason}", safe(path))?;
        }
        Ok(())
    }
}

// Only a primary diagnostic inside the exact old text counts as evidence.
// Errors elsewhere can be caused by other changes to the same client.
fn evidence(
    client: &Client,
    file: driver::FileId,
    analysis: &Analysis,
    changes: &BTreeMap<String, Change>,
    report: &mut Report,
) -> (bool, bool) {
    let mut found: BTreeMap<(&str, Place), BTreeSet<&str>> = BTreeMap::new();
    let mut unrelated = false;
    for d in analysis.diagnostics.iter().filter(|d| d.is_error()) {
        if let (Some(Location::Span(span)), Some(code)) = (&d.location, d.code)
            && span.file == file
            && let Some(reference) = client.innermost(span.range, code)
            && let Some(name) = reference.key.as_deref()
            && changes.contains_key(name)
        {
            let at = Place::span(&analysis.sources, driver::Span::new(file, reference.range));
            found.entry((name, at)).or_default().insert(code);
        } else {
            unrelated = true;
        }
    }
    let failed = !found.is_empty();
    for ((name, at), codes) in found {
        let change = &changes[name];
        report.push(EL518, || {
            let codes = codes.into_iter().collect::<Vec<_>>().join(", ");
            change.finding(EL518)
                .message(format!("{} — the previous client produced {codes} at this reference when checked against the current Pome.", change.name))
                .related("baseline_reference", at)
        });
    }
    (failed, unrelated)
}

pub(super) fn check(
    clients: BTreeMap<String, Client>,
    mut environment: Option<Environment>,
    changes: &BTreeMap<String, Change>,
    report: &mut Report,
) {
    let mut coverage = Coverage {
        limit: MAX_REPLAYS,
        ..Coverage::default()
    };
    let mut control = None;
    for (path, client) in clients {
        if !client
            .refs
            .iter()
            .any(|r| r.key.as_ref().is_some_and(|k| changes.contains_key(k)))
        {
            continue;
        }
        coverage.candidates += 1;
        let Some(env) = environment.as_mut() else {
            coverage.skip(path, "snapshot_unavailable");
            continue;
        };
        let Some(current) = env.paths.get(&path) else {
            coverage.skip(path, "moved_or_deleted");
            continue;
        };
        let Ok(text) = env.files.read_to_string(current) else {
            coverage.skip(path, "snapshot_unavailable");
            continue;
        };
        if text == client.source {
            // This exact client already passed the main type check.
            coverage.unchanged += 1;
            continue;
        }
        if coverage.replayed >= coverage.limit {
            coverage.skip(path, "budget_exhausted");
            continue;
        }
        // First make sure the frozen project can stand on its own. A missing
        // input must not turn into a spurious backwards-compatibility error.
        if !*control.get_or_insert_with(|| {
            let (analysis, valid) = env.check();
            valid && !analysis.has_errors()
        }) {
            coverage.skip(path, "snapshot_unavailable");
            continue;
        }
        env.files.set(current.clone(), client.source.clone());
        let (analysis, valid) = env.check();
        env.files.remove(current);
        coverage.replayed += 1;
        let Some(file) = analysis
            .sources
            .file_id(current)
            .filter(|&id| analysis.sources[id].text() == client.source)
        else {
            coverage.skip(path, "snapshot_unavailable");
            continue;
        };
        let (failed, unrelated) = evidence(&client, file, &analysis, changes, report);
        coverage.failed += usize::from(failed);
        if unrelated || (!valid && !failed) {
            coverage.skip(path, "other_errors");
        }
    }
    if coverage.unassessed > 0 {
        report.skipped.insert(EL518, coverage.unassessed);
    }
    report.api_replay = Some(coverage);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frozen_replay_does_not_read_an_edit_from_disk() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("src")).unwrap();
        std::fs::write(root.join("Pome.toml"), "").unwrap();
        let api = root.join("src/api.emel");
        let source = "pub fn cost(n: Int) { n * 2 }";
        std::fs::write(&api, source).unwrap();
        std::fs::write(
            root.join("src/lib.emel"),
            "import Api\npub fn fee() -> Int { Api.cost(6) }",
        )
        .unwrap();
        let input = Input::resolve(&driver::OsFs, root).unwrap();
        let (analysis, _) = driver::check(&driver::OsFs, &input, &mut Typecheck::default());
        assert!(!analysis.has_errors());
        let env = Environment::freeze(
            &input,
            &analysis,
            Some(""),
            #[cfg(not(feature = "emela-0-29"))]
            driver::Library::default(),
        );
        std::fs::write(&api, "pub fn cost(n: Int) { n > 0 }").unwrap();
        let (updated, _) = driver::check(&driver::OsFs, &input, &mut Typecheck::default());
        assert!(updated.has_errors());
        let (replayed, valid) = env.check();
        assert!(valid && !replayed.has_errors());
        assert_eq!(
            env.files
                .read_to_string(&env.paths["src/api.emel"])
                .unwrap(),
            source
        );
    }
}
