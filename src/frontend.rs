//! Reuse the compiler's project discovery, tests, local dependencies, and type checker.
//! No dependency source or network transport is available during analysis.
use std::io::{self, Read};
use std::path::Path;

use emela_driver::{self as driver, FileSystem, Input, MemoryFiles, OsFs, SourceDb, Typecheck};
use emela_pome::fetch::{
    Fetcher,
    config::Config,
    transport::{Response, Transport},
};

use crate::report::{Finding, Report};
use crate::rules;

struct Offline;
impl Transport for Offline {
    fn get(&self, _: &str) -> Result<Response, String> {
        Err("Fetching dependencies is disabled.".into())
    }
}

pub fn inspect(path: &Path, experimental: Vec<String>, report: &mut Report) {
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
        check(&memory, Path::new("/stdin.emel"), experimental, report);
    } else {
        check(&OsFs, path, experimental, report);
    }
}

fn check(fs: &dyn FileSystem, path: &Path, experimental: Vec<String>, report: &mut Report) {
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
            return;
        }
    };
    if !input.single_file {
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
            return;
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
                    return;
                }
                report.fail(Finding::error(
                    "CLI003",
                    e.to_string(),
                    "Check Pome.toml and Pome.lock. Prepare dependencies with emela pome install before offline inspection.",
                ));
                return;
            }
        };
    }
    // 0.29 always uses its bundled library. Later versions can override it.
    #[cfg(feature = "emela-0-29")]
    let mut frontend = Typecheck::default();
    #[cfg(not(feature = "emela-0-29"))]
    let mut frontend = {
        let lib_dir = driver::lib_dir(|name| std::env::var_os(name));
        let library = match driver::Library::load(&OsFs, lib_dir.as_deref()) {
            Ok(lib) => lib,
            Err(errors) => {
                let sources = SourceDb::new();
                for d in errors {
                    report.fail(Finding::compiler(&sources, &d));
                }
                return;
            }
        };
        Typecheck::default().with_library(&library)
    };
    let (mut analysis, program) = driver::check(fs, &input, &mut frontend);
    if let Err(d) = driver::project_target(fs, &input) {
        analysis.diagnostics.push(d);
    }
    report.files = analysis
        .files
        .iter()
        .filter(|(m, _)| rules::project_module(&analysis, *m))
        .count();
    for d in &analysis.diagnostics {
        if d.is_error() {
            report.fail(Finding::compiler(&analysis.sources, d));
        } else {
            report.compiler_warnings += 1;
        }
    }
    if analysis.has_errors() {
        return;
    }
    if report.files == 0 {
        report.fail(Finding::error(
            "CLI004",
            "No project modules to inspect.",
            "Check the Pome source and test roots, file names, and enabled features.",
        ));
        return;
    }
    let Some(program) = program else {
        report.fail(Finding::error(
            "CLI005",
            "The compiler did not produce a checked program.",
            "Check the project with the matching Emela compiler.",
        ));
        return;
    };
    rules::inspect(&analysis, &program, &frontend, report);
}
