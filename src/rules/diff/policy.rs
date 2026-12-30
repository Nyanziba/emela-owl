//! Manifest and policy changes. Configuration in Git is data for comparison
//! only, never authority to modify files, execute a command, or hide results.
use crate::{
    config::Config,
    git::Revision,
    report::{Finding, Place, Report},
    rule::Rule::*,
};
use emela_driver::FileSystem;
use std::path::Path;

pub(crate) fn compare(git: &Revision, before: &Report, report: &mut Report) {
    if report.selected(EL513)
        && let Some(src) = &report.inputs.manifest
        && let Some(old) = &before.inputs.manifest
    {
        let parse = super::super::design::packages;
        match (parse(old), parse(src)) {
            (Ok(a), Ok(b)) => {
                let names: std::collections::BTreeSet<_> = a.iter().map(|(_, n)| n).collect();
                let added: Vec<_> = b
                    .iter()
                    .filter(|(_, n)| !names.contains(n))
                    .map(|(_, n)| n.as_str())
                    .collect();
                let max = report.inputs.policy.max_added_dependencies.unwrap_or(2);
                if added.len() > max {
                    report.push(EL513, || {
                        Finding::lint(EL513, Place::at_path("Pome.toml".into()))
                            .message(format!(
                                "{} new direct dependencies (limit {max}): {}",
                                added.len(),
                                added.join(", ")
                            ))
                            .related("baseline_manifest", Place::at_path("Pome.toml".into()))
                    });
                }
            }
            _ => report.fail(crate::config::invalid(
                "could not compare dependencies in Pome.toml",
            )),
        }
    }
    if report.selected(EL514) {
        match git.outside_scope(&report.inputs.base, &report.inputs.policy) {
            Ok(changes) => {
                for (name, exists) in changes {
                    let at = Place::at_path(name);
                    report.push(EL514, || {
                        if exists {
                            Finding::lint(EL514, at)
                        } else {
                            Finding::removed(EL514, &at, false)
                        }
                    });
                }
            }
            Err(e) => report.fail(Finding::error(
                "GIT003",
                e.to_string(),
                "Check the local files and allowed_paths policy.",
            )),
        }
    }
    if report.selected(EL515) {
        if report
            .inputs
            .suppression_path
            .iter()
            .chain(report.inputs.config_path.iter())
            .any(|p| p.is_symlink())
        {
            report.fail(Finding::error(
                "GIT003",
                "Cannot compare a linked policy or saved baseline.",
                "Specify the regular file used for this inspection.",
            ));
            return;
        }
        if let Some(path) = report
            .inputs
            .suppression_path
            .clone()
            .and_then(|p| p.canonicalize().ok())
            && git.contains(&path)
            && let Err(reason) = suppression(git, &path, report)
        {
            report.fail(Finding::error(
                "GIT003",
                reason,
                "Compare valid saved baselines from the same frontend.",
            ));
        }
        // An explicit --config still selects exactly one file. Otherwise
        // check both conventional names, including deletions at either path.
        let paths = if let Some(path) = &report.inputs.config_path {
            vec![path.canonicalize().unwrap_or_else(|_| path.to_owned())]
        } else {
            ["emela-owl.toml", "emela-lint.toml"]
                .map(|file| report.inputs.base.join(file))
                .into()
        };
        for path in paths {
            if !git.contains(&path) {
                report.active_rules.remove(&EL515);
                report
                    .unavailable_rules
                    .insert(EL515, "configuration is outside the Git repository".into());
                if report.inputs.explicitly_selected {
                    report.fail(Finding::error(
                        "GIT003",
                        "Cannot compare settings outside this repository.",
                        "Specify a tracked configuration file.",
                    ));
                }
                return;
            }
            if let Err(e) = settings(git, &path, report) {
                report.fail(Finding::error(
                    "GIT003",
                    e,
                    "Check the current and previous lint configurations.",
                ));
            }
        }
    }
}
fn relaxed(a: &Config, b: &Config) -> bool {
    let raised = |a: Option<usize>, b: Option<usize>| a.is_some_and(|x| b.is_none_or(|y| y > x));
    crate::audit::relaxed(&a.exception, &b.exception)
        || (a.review && !b.review)
        || a.deny_imports.iter().any(|x| !b.deny_imports.contains(x))
        || a.forbid_calls.iter().any(|x| !b.forbid_calls.contains(x))
        || raised(a.max_coupling, b.max_coupling)
        || raised(a.max_public_functions, b.max_public_functions)
        || raised(a.max_module_functions, b.max_module_functions)
        || a.max_added_dependencies.unwrap_or(2) < b.max_added_dependencies.unwrap_or(2)
        || (!a.allowed_paths.is_empty()
            && (b.allowed_paths.is_empty() || b.allowed_paths.iter().any(|v| !a.permits(v))))
}

fn previous(git: &Revision, path: &Path) -> Result<Option<String>, String> {
    if path.is_symlink() {
        return Err("Cannot compare a linked configuration file.".into());
    }
    git.is_file(path)
        .then(|| git.read_to_string(path))
        .transpose()
        .map_err(|e| e.to_string())
}

fn location(path: &Path, report: &Report) -> Place {
    Place::at_path(
        path.strip_prefix(&report.inputs.base)
            .unwrap_or(path)
            .to_string_lossy()
            .into_owned(),
    )
}

fn settings(git: &Revision, path: &Path, report: &mut Report) -> Result<(), String> {
    let before = previous(git, path)?;
    if let Some(ledger) = &mut report.inputs.ledger {
        ledger.policy_compared = true;
    }
    // Use the exact policy parsed at startup when explicitly selected.
    // A conventional policy found on disk is for comparison only.
    let current = if report.inputs.config_path.is_some() {
        Some(report.inputs.policy.clone())
    } else {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        };
        if text == before {
            return Ok(());
        }
        text.as_deref().map(Config::parse).transpose()?
    };
    let old = before
        .as_deref()
        .map(Config::parse)
        .transpose()?
        .unwrap_or_default();
    if current.as_ref().is_none_or(|new| relaxed(&old, new)) {
        let at = location(path, report);
        report.push(EL515, || {
            if before.is_none() {
                Finding::lint(EL515, at).message(
                    "A newly added policy expands suppression allowances or relaxes the default limits.".to_owned(),
                )
            } else {
                Finding::removed(EL515, &at, current.is_some())
            }
        });
    }
    Ok(())
}

fn suppression(git: &Revision, path: &Path, report: &mut Report) -> Result<(), String> {
    let before = previous(git, path)?;
    let after = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let extra = crate::baseline::widened(before.as_deref(), &after)?;
    report.inputs.compared_baseline = Some(after.into_bytes());
    if let Some(ledger) = &mut report.inputs.ledger {
        ledger.baseline_compared = true;
    }
    if extra != 0 {
        let at = location(path, report);
        report.push(EL515, || {
            let f = Finding::lint(EL515, at.clone()).message(format!(
                "The selected baseline now accepts {extra} additional occurrence(s) with --new-only."
            ));
            if before.is_some() { f.related("baseline_suppressions", at) } else { f }
        });
    }
    Ok(())
}
