//! Reuse the compiler's project discovery, tests, local dependencies, and type checker.
//! No dependency source or network transport is available during analysis.
use std::io::{self, Read};
use std::path::Path;

use emela_driver::{self as driver, FileSystem, Input, MemoryFiles, SourceDb, Typecheck};
use emela_pome::fetch::{
    Fetcher,
    config::Config,
    transport::{Response, Transport},
};

use crate::git::Revision;
use crate::report::{Baseline, Finding, Report};
use crate::rules;

struct Offline;
impl Transport for Offline {
    fn get(&self, _: &str) -> Result<Response, String> {
        Err("Fetching dependencies is disabled.".into())
    }
}

pub fn inspect(fs: &dyn FileSystem, path: &Path, experimental: Vec<String>, report: &mut Report) {
    if path == Path::new("-") {
        let mut src = String::new();
        if let Err(e) = io::stdin().read_to_string(&mut src) {
            report.fail(Finding::error(
                "CLI002",
                format!("Could not read stdin: {e}"),
                "Provide UTF-8 Emela source.",
            ));
            return;
        }
        let memory = MemoryFiles::new([("/stdin.emel", src)]);
        check(
            &memory,
            Path::new("/stdin.emel"),
            experimental,
            report,
            false,
        );
    } else {
        let Some((input, current)) = check(fs, path, experimental.clone(), report, false) else {
            return;
        };
        let Some(reference) = report.reference.clone() else {
            return;
        };
        let git = match Revision::open(&input.base, &reference) {
            Ok(git) => git,
            Err(e) => {
                report.fail(Finding::error(
                    "GIT001",
                    format!("Baseline: {e}"),
                    "Provide a locally available Git commit and its common history with HEAD.",
                ));
                return;
            }
        };
        report.baseline = Some(Baseline {
            reference,
            commit: git.commit.clone(),
            is_head: git.is_head,
            external_dependencies: false,
        });
        if !input.single_file && !git.is_file(&input.base.join("Pome.toml")) {
            report.fail(Finding::error(
                "GIT002",
                "Baseline: no Pome.toml at the project root.",
                "Compare against a commit containing the same Pome project.",
            ));
            return;
        }
        let mut historical = Report::new(&crate::Args::default());
        if report.selected(crate::Rule::EL518) {
            historical.active_rules.insert(crate::Rule::EL518);
        }
        if report.inputs.compare_git {
            historical.active_rules.clone_from(&report.active_rules);
            historical.inputs.policy.clone_from(&report.inputs.policy);
            historical.inputs.collect_keys = true;
            historical.ignored = report.ignored.keys().map(|r| (*r, 0)).collect();
        }
        let target = if input.single_file {
            input.entry.as_deref().unwrap_or(&input.base)
        } else {
            &input.base
        };
        let result = check(&git, target, experimental, &mut historical, true);
        if let Some(b) = &mut report.baseline {
            b.external_dependencies = git.external.get();
        }
        match result {
            Some((old_input, old))
                if old_input.single_file == input.single_file && old_input.base == input.base =>
            {
                rules::diff::policy::compare(&git, &historical, report);
                rules::diff::compare(old, current, report);
                if report.inputs.compare_git && report.complete {
                    crate::baseline::against_git(&historical, report);
                }
            }
            Some(_) => report.fail(Finding::error(
                "GIT002",
                "Baseline: project boundaries changed.",
                "Compare the same standalone file or Pome on both sides.",
            )),
            None => report.baseline_errors(historical),
        }
    }
}

// A snapshot owns only the cross-revision information. Neither compiler
// instance nor any of its arena IDs survives between the two checks.
fn check(
    fs: &dyn FileSystem,
    path: &Path,
    experimental: Vec<String>,
    report: &mut Report,
    historical: bool,
) -> Option<(Input, rules::diff::Snapshot)> {
    #[cfg(feature = "emela-0-29")]
    let resolved = Input::resolve(fs, path).map(|mut input| {
        input.experimental = experimental;
        input
    });
    #[cfg(not(feature = "emela-0-29"))]
    let resolved = Input::resolve_with(fs, path, experimental);
    let mut input = match resolved {
        Ok(input) => input.with_tests(fs),
        Err(d) => {
            report.fail(Finding::compiler(&SourceDb::new(), &d));
            return None;
        }
    };
    report.inputs.base = input.base.clone();
    report.project(input.single_file);
    if !input.single_file {
        let manifest = input.base.join("Pome.toml");
        if fs.is_file(&manifest) {
            match fs.read_to_string(&manifest) {
                Ok(raw) => report.inputs.manifest = Some(raw),
                Err(e) => {
                    report.fail(Finding::error("CLI003", e.to_string(), "Read Pome.toml."));
                    return None;
                }
            }
        } else {
            report.project(true);
        }
        // Only cache location is relevant. In particular, Direct must not invoke git,
        // even for private Pomes or when the user's usual proxy list includes it.
        let cache = std::env::var_os("EMELA_POME_CACHE")
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::home_dir().map(|h| h.join(".emela/pomes")));
        let Some(cache_dir) = cache else {
            report.fail(Finding::error(
                "CLI003",
                "Cannot determine the Pome cache directory.",
                "Set EMELA_POME_CACHE.",
            ));
            return None;
        };
        let config = Config {
            sources: vec![],
            sumdb: None,
            private: vec![],
            cache_dir,
        };
        let fetcher = Fetcher::new(config, Offline);
        input.dependencies = match driver::project_dependencies(fs, &input.base, &fetcher, true) {
            Ok(d) => d,
            Err(e) => {
                #[cfg(not(feature = "emela-0-29"))]
                if let Some(d) = driver::dependency_diagnostic(&e) {
                    let mut sources = SourceDb::new();
                    sources.set_base(input.base.clone());
                    report.fail(Finding::compiler(&sources, &d));
                    return None;
                }
                report.fail(Finding::error(
                    "CLI003",
                    e.to_string(),
                    "Check Pome.toml and Pome.lock. Prepare dependencies with emela pome install before offline inspection.",
                ));
                return None;
            }
        };
    }
    // 0.29 always uses its bundled library. Later versions can override it.
    #[cfg(feature = "emela-0-29")]
    let mut frontend = Typecheck::default();
    #[cfg(not(feature = "emela-0-29"))]
    let library = {
        let lib_dir = driver::lib_dir(|name| std::env::var_os(name));
        match driver::Library::load(&driver::OsFs, lib_dir.as_deref()) {
            Ok(lib) => lib,
            Err(errors) => {
                let sources = SourceDb::new();
                for d in errors {
                    report.fail(Finding::compiler(&sources, &d));
                }
                return None;
            }
        }
    };
    #[cfg(not(feature = "emela-0-29"))]
    let mut frontend = Typecheck::default().with_library(&library);
    // Pass pre-check errors into the driver's lint stage so it skips lint-only
    // diagnostics on invalid projects, exactly as the matching compiler does.
    let found = driver::project_target(fs, &input).err();
    let (analysis, program) = {
        let check = |frontend: &mut Typecheck| {
            let (mut analysis, program) = driver::check(fs, &input, frontend);
            analysis.diagnostics.splice(0..0, found.iter().cloned());
            (analysis, program)
        };
        #[cfg(feature = "emela-0-29")]
        let result = check(&mut frontend);
        #[cfg(not(feature = "emela-0-29"))]
        let result = if report.official.mode == "lint" {
            driver::lint(fs, &input, &mut frontend, found.as_slice())
        } else {
            check(&mut frontend)
        };
        result
    };
    report.official.ran = report.official.mode != "off";
    report.files = analysis
        .files
        .iter()
        .filter(|(m, _)| rules::project_module(&analysis, *m))
        .count();
    if let Some(ledger) = &mut report.inputs.ledger {
        for (module, file) in analysis.files.iter() {
            if rules::project_module(&analysis, module) {
                ledger.checked.insert(
                    analysis
                        .sources
                        .display_path(analysis.sources[*file].path()),
                );
            }
        }
        if report.inputs.manifest.is_some() {
            ledger.checked.insert("Pome.toml".into());
        }
    }
    for d in &analysis.diagnostics {
        if d.is_error() {
            report.fail(Finding::compiler(&analysis.sources, d));
        } else {
            report.compiler_warnings += 1;
            if let Some(plan) = &mut report.inputs.plan {
                let detail = Finding::compiler(&analysis.sources, d);
                let key = (detail.location.map(|p| p.path), detail.id, detail.message);
                *plan.warnings.entry(key).or_default() += 1;
            }
            if report.official.ran {
                let mut warning = Finding::compiler(&analysis.sources, d);
                warning.blocking = report.official.deny;
                report.diagnostics.push(warning);
            }
        }
    }
    if analysis.has_errors() {
        return None;
    }
    if report.files == 0 {
        report.fail(Finding::error(
            "CLI004",
            "No project modules to inspect.",
            "Check the Pome source and test roots, file names, and enabled features.",
        ));
        return None;
    }
    let Some(program) = program else {
        report.fail(Finding::error(
            "CLI005",
            "The compiler did not produce a checked program.",
            "Check the project with the matching Emela compiler.",
        ));
        return None;
    };
    let mut snapshot = rules::inspect(&analysis, &program, &frontend, report, historical)?;
    if !historical && report.selected(crate::Rule::EL518) {
        snapshot.environment = Some(rules::diff::replay::Environment::freeze(
            &input,
            &analysis,
            report.inputs.manifest.as_deref(),
            #[cfg(not(feature = "emela-0-29"))]
            library,
        ));
    }
    Some((input, snapshot))
}
