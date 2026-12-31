//! Exercise the actual binaries and inspect the concrete syntax of the same files.
//! No parser snapshots are shared between the two pinned compiler revisions.
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use common::{cmd, ids, path};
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
        // The two next Pomes enable ensure. Markup depends on the suffix.
        let features = syntax::SyntaxFeatures {
            ensure: file.starts_with(cases().join("next"))
                && !file.starts_with(cases().join("next/invalid")),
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

// The parser keeps a USE_EXPR node for the migration diagnostic in 0.30.
fn invalid_only(kind: SyntaxKind) -> bool {
    matches!(kind, AS_KW | RESERVED_KW | ERROR_TOKEN | ERROR)
        || (kind == USE_EXPR && !cfg!(feature = "emela-0-29"))
}

// Only typechecked, lint-clean programs may contribute to this set. A parser
// that merely recovers an expected node from invalid input must not count.
#[test]
fn covers_the_pinned_grammar_in_working_examples() {
    let mut seen = BTreeSet::new();
    for root in roots("valid") {
        let report = path(&root, &["--deny-review", "--official"], 0);
        // The common examples still exercise 0.29's option-error-operators
        // switch and handler syntax. 0.30 reports three migration warnings.
        let expected: &[&str] =
            if !cfg!(feature = "emela-0-29") && root == cases().join("common/valid") {
                &["W2304", "W4004", "W4004"]
            } else {
                &[]
            };
        assert_eq!(ids(&report), expected, "{root:?}: {report}");
        assert_eq!(report["compiler_warnings"], expected.len(), "{root:?}");
        let files = sources(&root);
        assert_eq!(report["files"], files.len(), "unloaded module in {root:?}");
        for file in files {
            collect_kinds(&file, true, &mut seen);
        }
    }
    #[cfg(feature = "emela-0-29")]
    {
        let legacy = cases().join("common/legacy.emel");
        let report = path(&legacy, &["--deny-review", "--official"], 0);
        assert_eq!(ids(&report), ["W4401"]);
        collect_kinds(&legacy, true, &mut seen);
    }

    // EOF is lookahead, __LAST is a sentinel.
    let expected: BTreeSet<_> = (0..__LAST as u16)
        .map(SyntaxKind::from_raw)
        .filter(|&k| k != EOF && !invalid_only(k))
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
    #[cfg(not(feature = "emela-0-29"))]
    {
        let legacy = cases().join("common/legacy.emel");
        let report = path(&legacy, &["--deny-review"], 2);
        assert_eq!(ids(&report), ["E4410"]);
        collect_kinds(&legacy, false, &mut seen);
    }
    for kind in (0..__LAST as u16)
        .map(SyntaxKind::from_raw)
        .filter(|&k| invalid_only(k))
    {
        assert!(seen.contains(&kind), "missing invalid case: {kind:?}");
    }
}

type Marker = (String, u32, String);

// Read real comment tokens so that strings and markup with "# expect" do not
// accidentally become annotations. Duplicate markers on one line are significant.
fn markers(root: &Path, prefix: &str) -> Vec<Marker> {
    let mut markers = vec![];
    for file in sources(root) {
        let text = fs::read_to_string(&file).unwrap();
        let lines = line_index::LineIndex::new(&text);
        let tree = parse(&file, &text).syntax();
        let name = file
            .strip_prefix(root)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/");
        for token in tree
            .descendants_with_tokens()
            .filter_map(|t| t.into_token())
        {
            if token.kind() == COMMENT
                && let Some(ids) = token.text().strip_prefix(prefix)
            {
                let line = lines.line_col(token.text_range().start()).line + 1;
                for id in ids.split_whitespace() {
                    markers.push((name.clone(), line, id.to_owned()));
                }
            }
        }
    }
    markers.sort();
    markers
}

// The 0.4 fixtures also exercise rules with explicit policy and Git requirements.
fn original_catalogue() -> BTreeSet<String> {
    let output = cmd().args(["--list-rules", "--json"]).output().unwrap();
    assert!(output.status.success());
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    value["rules"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["id"].as_str().unwrap() <= "EL407")
        .map(|r| r["id"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn every_rule_has_a_close_counterexample() {
    let root = cases().join("common/near_miss");
    let report = path(&root, &["--deny-review"], 0);
    assert!(ids(&report).is_empty(), "{report}");
    assert_eq!(report["files"], sources(&root).len());
    assert_eq!(
        report["skipped"]["EL103"], 0,
        "counterexamples must be compared"
    );
    let mut cases = markers(&root, "# keep ");
    let near = self::cases().join("review/near_miss");
    let report = path(&near, &["--deny-review"], 0);
    assert!(ids(&report).is_empty(), "{report}");
    assert_eq!(report["files"], sources(&near).len());
    cases.extend(markers(&near, "# keep "));
    // The version-specific projects contain paired positive and negative examples.
    cases.extend(markers(
        &self::cases().join("review").join(VERSION_CASES),
        "# keep ",
    ));
    let rules = cases.iter().map(|(_, _, id)| id.clone()).collect();
    assert_eq!(original_catalogue(), rules);
    println!(
        "{} counterexamples across {} rules",
        cases.len(),
        rules.len()
    );
}

#[test]
fn detects_only_marked_findings_including_version_specific_syntax() {
    let mut covered = BTreeSet::new();
    for root in roots("findings").chain([
        cases().join("review/findings"),
        cases().join("review").join(VERSION_CASES),
    ]) {
        let expected = markers(&root, "# expect ");
        let blocking = expected.iter().any(|(_, _, id)| id.starts_with("EL0"));
        let report = path(&root, &["--review"], i32::from(blocking));
        assert_eq!(report["files"], sources(&root).len());
        if root == cases().join("common/findings") {
            assert_eq!(
                report["skipped"]["EL103"], 0,
                "all common examples must be compared"
            );
        }
        let mut actual = Vec::new();
        for d in report["diagnostics"].as_array().unwrap() {
            let at = &d["location"];
            let id = d["id"].as_str().unwrap().to_owned();
            assert_eq!(d["source"], "emela-lint");
            assert_eq!(d["blocking"], id.starts_with("EL0"));
            assert_eq!(
                d["level"],
                if id.starts_with("EL0") {
                    "warning"
                } else {
                    "review"
                }
            );
            assert!(at["end"]["byte"].as_u64().unwrap() > at["start"]["byte"].as_u64().unwrap());
            covered.insert(id.clone());
            actual.push((
                at["path"].as_str().unwrap().to_owned(),
                at["start"]["line"].as_u64().unwrap() as u32,
                id,
            ));
        }
        actual.sort();
        println!("{root:?}: {} findings", actual.len());
        let mut delta = BTreeMap::<Marker, i32>::new();
        for marker in actual {
            *delta.entry(marker).or_default() += 1;
        }
        for marker in expected {
            *delta.entry(marker).or_default() -= 1;
        }
        delta.retain(|_, count| *count != 0);
        assert!(
            delta.is_empty(),
            "{root:?}: extra (+) or missing (-) findings: {delta:?}"
        );
    }
    covered.retain(|id| id.as_str() <= "EL407");
    assert_eq!(covered, original_catalogue());
}

// The index is a navigation aid. Derive its links from the same parser as
// the coverage checks, and verify them without writing in ordinary test runs.
#[test]
fn syntax_index_links_to_the_actual_examples() {
    let mut entries = BTreeMap::new();
    let valid = roots("valid").flat_map(|root| sources(&root));
    let invalid = roots("invalid").flat_map(|root| sources(&root));
    let legacy = (cases().join("common/legacy.emel"), invalid_only(USE_EXPR));
    for (file, broken) in valid
        .map(|p| (p, false))
        .chain([legacy])
        .chain(invalid.map(|p| (p, true)))
    {
        let text = fs::read_to_string(&file).unwrap();
        let lines = line_index::LineIndex::new(&text);
        let rel = file
            .strip_prefix(cases())
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/");
        for elem in parse(&file, &text).syntax().descendants_with_tokens() {
            let kind = elem.kind();
            if broken != invalid_only(kind) {
                continue;
            }
            entries.entry(kind).or_insert_with(|| {
                let line = lines.line_col(elem.text_range().start()).line + 1;
                format!("[{rel} L{line}](../{rel}#L{line})")
            });
        }
    }
    let version = if cfg!(feature = "emela-0-29") {
        "0.29.3"
    } else {
        "0.30.0"
    };
    let mut page = format!(
        "# Emela {version} の構文索引\n\n[検査例の使い方](../README.md)に戻る\n\n各行のリンクは、この種類が実際に現れるコードを開きます。通常の構文は型検査を通った例から選びました。`EOF` と `__LAST` は構文木に出現しないため除外しています。\n"
    );
    for (i, title) in ["構文ノード", "トークン", "不正入力と構文回復"]
        .iter()
        .enumerate()
    {
        let mut rows = Vec::new();
        for (&kind, link) in &entries {
            let group = match kind {
                _ if invalid_only(kind) => 2,
                _ if kind < ROOT => 1,
                _ => 0,
            };
            if group == i {
                rows.push(format!("| `{kind:?}` | {link} |"));
            }
        }
        rows.sort();
        writeln!(
            page,
            "\n## {title}（{} 種類）\n\n| SyntaxKind | 該当箇所 |\n|---|---|\n{}",
            rows.len(),
            rows.join("\n")
        )
        .unwrap();
    }
    let dest = cases().join(VERSION_CASES).join("SYNTAX.md");
    if std::env::var("EMELA_LINT_UPDATE_INDEX").as_deref() == Ok("1") {
        fs::write(&dest, &page).unwrap();
    }
    assert!(
        fs::read_to_string(&dest).as_deref().ok() == Some(page.as_str()),
        "{dest:?} is stale. Rerun with EMELA_LINT_UPDATE_INDEX=1"
    );
}
