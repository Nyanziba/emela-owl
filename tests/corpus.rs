//! Exercise the actual binaries and inspect the concrete syntax of the same files.
//! No parser snapshots are shared between the two pinned compiler revisions.
mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use common::{ids, path};
#[cfg(not(feature = "emela-0-29"))]
use emela_syntax as syntax;
#[cfg(feature = "emela-0-29")]
use emela_syntax_029 as syntax;
use syntax::SyntaxKind::{self, *};

const VERSION_CASES: &str = if cfg!(feature = "emela-0-29") {
    "v029"
} else {
    "next"
};

fn cases() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("cases")
}

fn roots(group: &str) -> impl Iterator<Item = PathBuf> + '_ {
    ["common", VERSION_CASES]
        .into_iter()
        .map(move |v| cases().join(v).join(group))
}

fn sources(dir: &Path) -> Vec<PathBuf> {
    let mut result = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let file = entry.unwrap().path();
        if file.is_dir() && file.file_name().unwrap() != "target" {
            result.extend(sources(&file));
        } else if matches!(
            file.extension().and_then(|s| s.to_str()),
            Some("emel" | "emelx")
        ) {
            result.push(file);
        }
    }
    result.sort();
    result
}

fn parse(file: &Path, source: &str) -> syntax::Parse {
    #[cfg(feature = "emela-0-29")]
    {
        let _ = file;
        syntax::parse(source)
    }
    #[cfg(not(feature = "emela-0-29"))]
    {
        // Only the next/valid Pome enables ensure. Markup depends on the suffix.
        let features = syntax::SyntaxFeatures {
            ensure: file.starts_with(cases().join("next/valid")),
            ..Default::default()
        };
        syntax::parse_with(source, features.in_file(file))
    }
}

fn collect_kinds(file: &Path, valid: bool, kinds: &mut BTreeSet<SyntaxKind>) {
    let text = fs::read_to_string(file).unwrap();
    let parsed = parse(file, &text);
    if valid {
        assert!(
            parsed.diagnostics().is_empty(),
            "{file:?}: {:?}",
            parsed.diagnostics()
        );
    }
    let root = parsed.syntax();
    assert_eq!(root.text().to_string(), text, "lossless parse of {file:?}");
    kinds.insert(root.kind());
    kinds.extend(root.descendants_with_tokens().map(|it| it.kind()));
}

// Only typechecked, lint-clean programs may contribute to this set. A parser
// that merely recovers an expected node from invalid input must not count.
#[test]
fn covers_the_pinned_grammar_in_working_examples() {
    let mut seen = BTreeSet::new();
    for root in roots("valid") {
        let report = path(&root, &["--deny-review"], 0);
        assert!(ids(&report).is_empty(), "{root:?}: {report}");
        assert_eq!(report["compiler_warnings"], 0, "{root:?}");
        let files = sources(&root);
        assert_eq!(report["files"], files.len(), "unloaded module in {root:?}");
        for file in files {
            collect_kinds(&file, true, &mut seen);
        }
    }
    // The two pins both accept `use E` as an expression but flag it W4401.
    let legacy = cases().join("common/legacy.emel");
    let report = path(&legacy, &["--deny-review"], 0);
    assert_eq!(report["compiler_warnings"], 1);
    assert!(ids(&report).is_empty());
    collect_kinds(&legacy, true, &mut seen);

    // EOF is lookahead, __LAST is a sentinel. These four kinds can only
    // appear in invalid programs and are required by the recovery test.
    let expected: BTreeSet<_> = (0..__LAST as u16)
        .map(SyntaxKind::from_raw)
        .filter(|k| !matches!(k, EOF | AS_KW | RESERVED_KW | ERROR_TOKEN | ERROR))
        .collect();
    let nodes = seen.range(ROOT..).count();
    println!(
        "{VERSION_CASES}: {nodes} nodes, {} tokens",
        seen.len() - nodes
    );
    let missing: Vec<_> = expected.difference(&seen).collect();
    assert!(missing.is_empty(), "missing in valid examples: {missing:?}");
    assert_eq!(seen, expected);
}

#[test]
fn invalid_files_fail_individually_and_cover_error_recovery() {
    let mut seen = BTreeSet::new();
    for root in roots("invalid") {
        let files = sources(&root);
        assert!(!files.is_empty());
        for file in files {
            let text = fs::read_to_string(&file).unwrap();
            let expected = text
                .lines()
                .next()
                .unwrap()
                .strip_prefix("# error ")
                .expect("missing error code");
            let flags = if file.extension().unwrap() == "emelx" {
                &["--experimental-markup"][..]
            } else {
                &[]
            };
            let report = path(&file, flags, 2);
            let errors = report["diagnostics"].as_array().unwrap();
            assert!(
                errors.iter().all(|d| d["source"] == "emela"
                    && d["level"] == "error"
                    && d["blocking"] == true),
                "{file:?}: {report}"
            );
            assert!(
                errors.iter().any(|d| d["id"] == expected),
                "expected {expected} in {file:?}: {report}"
            );
            collect_kinds(&file, false, &mut seen);
        }
    }
    for kind in [AS_KW, RESERVED_KW, ERROR_TOKEN, ERROR] {
        assert!(seen.contains(&kind), "missing invalid case: {kind:?}");
    }
}
