//! The self-hosted compiler owns the dialect, target and library checks. Its
//! output has no typed HIR for Owl, so only rules on written syntax apply.
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use emela_driver::{SourceDb, Span};
use emela_syntax::{DiagnosticCode, SyntaxKind, SyntaxNode};
use rowan::{GreenNodeBuilder, NodeOrToken, WalkEvent};
use serde::Serialize;

use crate::report::{Finding, Place, Report, safe};
use crate::{Args, Rule, rules};

#[derive(Default, Serialize)]
pub(crate) struct Coverage {
    compiler_passed: bool,
    syntax_skipped: Vec<String>,
}

impl Coverage {
    pub fn write(&self, out: &mut impl Write) -> io::Result<()> {
        let status = if self.compiler_passed {
            "passed"
        } else {
            "not verified"
        };
        writeln!(out, "Selfhost compiler: {status}. Owl syntax rules only.")?;
        for path in &self.syntax_skipped {
            writeln!(out, "Owl syntax unavailable for {}", safe(path))?;
        }
        Ok(())
    }
}

fn supports(rule: Rule) -> bool {
    matches!(rule, Rule::EL005 | Rule::EL407)
}

pub fn inspect(
    root: &Path,
    path: &Path,
    args: &Args,
    experimental: &[String],
    report: &mut Report,
) {
    report.active_rules.retain(|rule| {
        if !supports(*rule) {
            report
                .unavailable_rules
                .insert(*rule, "requires the official frontend".into());
        }
        supports(*rule)
    });
    if !experimental.is_empty() || args.only.iter().chain(&args.ignore).any(|r| !supports(*r)) {
        report.fail(Finding::error(
            "CLI001",
            "Unsupported rule or experimental feature in selfhost mode.",
            "Use EL005 and EL407 only. Other checks require the official frontend.",
        ));
        return;
    }
    if let Err(e) = check(root, path, report) {
        report.fail(Finding::error(
            "SH001", e.to_string(),
            "Use a trusted selfhost root containing seed/emelac.mjs and lib/prelude.emel, Node.js, and a readable Emela project or file.",
        ));
    }
}

fn check(root: &Path, path: &Path, report: &mut Report) -> io::Result<()> {
    let root = root.canonicalize()?;
    let seed = root.join("seed/emelac.mjs");
    let lib = root.join("lib");
    for required in [&seed, &lib.join("prelude.emel")] {
        if !required.is_file() {
            return Err(io::Error::other(format!("Missing {}", required.display())));
        }
    }
    let path = path.canonicalize()?;
    let parent = || {
        path.parent()
            .ok_or_else(|| io::Error::other("Cannot determine the project directory."))
    };
    let project = if path.ends_with("Pome.toml") && path.is_file() {
        parent()?
    } else {
        &path
    };
    let mut paths = Vec::new();
    let base = if project.is_dir() {
        collect(&project.join("src"), &mut paths)?;
        let tests = project.join("test");
        if tests.is_dir() {
            collect(&tests, &mut paths)?;
        }
        project
    } else if project.is_file() && project.extension().is_some_and(|e| e == "emel") {
        paths.push(project.to_owned());
        parent()?
    } else {
        return Err(io::Error::other(
            "Expected a project directory, Pome.toml or .emel file.",
        ));
    };
    if paths.is_empty() {
        return Err(io::Error::other("No selfhost modules to inspect."));
    }
    paths.sort();
    report.files = paths.len();
    // ROOT is trusted explicitly. Resolve both inputs before switching to a clean
    // working directory. Do not run programs or test code from the inspected tree.
    let tmp = tempfile::tempdir()?;
    let binary = tmp.path().join("test-runner");
    let output = Command::new("node")
        .arg(seed)
        .arg("test")
        .arg(project)
        .arg("--lib")
        .arg(lib)
        .args(["--opt-profile", "dev", "-o"])
        .arg(&binary)
        .current_dir(tmp.path())
        .output()
        .map_err(|e| io::Error::other(format!("Cannot start node: {e}")))?;
    if !output.status.success() {
        let detail = if output.stderr.is_empty() {
            &output.stdout
        } else {
            &output.stderr
        };
        let mut error = Finding::error(
            "SH002",
            format!(
                "emelac ({}): {}",
                output.status,
                String::from_utf8_lossy(detail).trim()
            ),
            "Fix the selfhost diagnostic and rerun Owl.",
        );
        error.source = "emela";
        error.location = compiler_location(
            &String::from_utf8_lossy(detail),
            base,
            &paths,
            project.is_file(),
        );
        report.fail(error);
        return Ok(());
    }
    if !binary.is_file() || binary.metadata()?.len() == 0 {
        return Err(io::Error::other("emelac produced no test runner."));
    }
    inspect_sources(base, paths, report)
}

fn inspect_sources(base: &Path, paths: Vec<PathBuf>, report: &mut Report) -> io::Result<()> {
    let mut coverage = Coverage {
        compiler_passed: true,
        ..Coverage::default()
    };
    for file in paths {
        let source = fs::read_to_string(&file)?;
        let tree = syntax(&source);
        let mut db = SourceDb::new();
        db.set_base(base.to_owned());
        let id = db.add(file, source);
        let Some(tree) = tree else {
            coverage.syntax_skipped.push(db.display_path(db[id].path()));
            continue;
        };
        rules::inspect_syntax(&tree, report, |range| {
            Place::span(&db, Span::new(id, range))
        });
    }
    if coverage.syntax_skipped.len() == report.files {
        report.fail(Finding::error(
            "SH003",
            "No selfhost modules were compatible with the Owl syntax parser.",
            "See the skipped source paths. Only the compiler check ran.",
        ));
    }
    report.selfhost = Some(coverage);
    Ok(())
}

// emelac reports module names and one-based UTF-8 byte columns. Keep the
// original message alone for library errors or ambiguous project modules.
fn compiler_location(message: &str, base: &Path, paths: &[PathBuf], single: bool) -> Option<Place> {
    let mut fields = message.strip_prefix("error: ")?.splitn(4, ':');
    let module = fields.next()?;
    let position = line_index::LineCol {
        line: fields.next()?.parse::<u32>().ok()?.checked_sub(1)?,
        col: fields.next()?.parse::<u32>().ok()?.checked_sub(1)?,
    };
    let mut candidates = paths.iter().filter(|path| {
        if single {
            return module == "Main";
        }
        let Ok(rel) = path.strip_prefix(base) else {
            return false;
        };
        let name = rel
            .with_extension("")
            .iter()
            .skip(1)
            .map(|part| {
                part.to_string_lossy()
                    .split('_')
                    .map(|s| {
                        let mut s = s.to_owned();
                        if let Some(first) = s.get_mut(..1) {
                            first.make_ascii_uppercase();
                        }
                        s
                    })
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join(".");
        name == module
    });
    let path = candidates.next()?;
    if candidates.next().is_some() {
        return None;
    }
    let mut db = SourceDb::new();
    db.set_base(base.to_owned());
    let id = db.add(path, fs::read_to_string(path).ok()?);
    let index = db[id].line_index();
    let offset = index.offset(position)?;
    if index.try_line_col(offset)? != position
        || !db[id].text().is_char_boundary(usize::from(offset))
    {
        return None;
    }
    Some(Place::span(
        &db,
        Span::new(id, rowan::TextRange::empty(offset)),
    ))
}

fn collect(root: &Path, paths: &mut Vec<PathBuf>) -> io::Result<()> {
    let mut pending = vec![root.to_owned()];
    let mut seen = BTreeSet::new();
    while let Some(dir) = pending.pop() {
        if !seen.insert(dir.canonicalize()?) {
            return Err(io::Error::other(format!(
                "Repeated directory {}",
                dir.display()
            )));
        }
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|e| e == "emel") {
                if !path.is_file() {
                    return Err(io::Error::other(format!("Not a file: {}", path.display())));
                }
                paths.push(path);
            }
        }
    }
    Ok(())
}

// Only called on compiler-accepted input. The two parsers disagree on some
// names and patterns. Parse same-width substitutes, then restore every token
// from the original text so branch comparison and diagnostic spans stay exact.
fn syntax(source: &str) -> Option<SyntaxNode> {
    let parsed = emela_syntax::parse(source);
    if parsed.diagnostics().is_empty() {
        return Some(parsed.syntax());
    }
    let mut adapted = source.to_owned();
    let mut prev = None;
    for token in emela_syntax::lex(source).tokens {
        use SyntaxKind::*;
        if token.kind.is_trivia() {
            continue;
        }
        let range = std::ops::Range::<usize>::from(token.range);
        let word = &source[range.clone()];
        match (prev, token.kind) {
            // A keyword in 0.30, still a function name in selfhost's checker.
            #[cfg(not(feature = "emela-0-29"))]
            (_, PROVIDE_KW) => adapted.replace_range(range, "xrovide"),
            (Some(DOT), UPPER_NAME) => adapted.replace_range(range, &"x".repeat(word.len())),
            (Some(DOT2), UNDERSCORE) => adapted.replace_range(range, "x"),
            (_, ERROR_TOKEN)
                if word.starts_with(|c: char| c.is_ascii_uppercase())
                    && word.contains('_')
                    && word.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') =>
            {
                adapted.replace_range(range, &word.replace('_', "x"));
            }
            _ => {}
        }
        prev = Some(token.kind);
    }
    let parsed = emela_syntax::parse(&adapted);
    // Selfhost permits mixing labelled and positional fields in a variant.
    // The official parser validates this after building the full variant.
    if parsed
        .diagnostics()
        .iter()
        .any(|d| d.code != DiagnosticCode::MixedVariantFields)
    {
        return None;
    }
    let mut tree = GreenNodeBuilder::new();
    for event in parsed.syntax().preorder_with_tokens() {
        match event {
            WalkEvent::Enter(NodeOrToken::Node(node)) => {
                tree.start_node(rowan::SyntaxKind(node.kind() as u16))
            }
            WalkEvent::Leave(NodeOrToken::Node(_)) => tree.finish_node(),
            WalkEvent::Enter(NodeOrToken::Token(t)) => tree.token(
                rowan::SyntaxKind(t.kind() as u16),
                &source[std::ops::Range::<usize>::from(t.text_range())],
            ),
            WalkEvent::Leave(NodeOrToken::Token(_)) => {}
        }
    }
    Some(SyntaxNode::new_root(tree.finish()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syntax_coverage_distinguishes_partial_and_empty_results() {
        let tmp = tempfile::tempdir().unwrap();
        let good = tmp.path().join("good.emel");
        let incompatible = tmp.path().join("incompatible.emel");
        fs::write(&good, "fn one() -> Int { 1 }").unwrap();
        fs::write(&incompatible, "fn broken(").unwrap();
        for (paths, complete) in [
            (vec![good, incompatible.clone()], true),
            (vec![incompatible], false),
        ] {
            let mut report = Report::new(&Args::default());
            report.files = paths.len();
            inspect_sources(tmp.path(), paths, &mut report).unwrap();
            assert_eq!(report.complete, complete);
            let coverage = report.selfhost.unwrap();
            assert!(coverage.compiler_passed);
            assert_eq!(coverage.syntax_skipped, ["incompatible.emel"]);
            if !complete {
                assert_eq!(report.diagnostics[0].id, "SH003");
            }
        }
    }

    #[test]
    fn selfhost_keeps_provide_as_an_identifier() {
        let text = "fn provide(n: Int) -> Int { n }\nfn next() -> Int { provide(2) }\n";
        assert_eq!(syntax(text).unwrap().to_string(), text);
    }

    #[test]
    fn syntax_preserves_dialect_tokens_and_exact_byte_offsets() {
        let source = r#"# Unicode 日本語
pub enum Target {
  LinuxX86_64
  Variant(Int, field: Int)
}
fn value(xs: List[Int]) -> Int {
  xs match {
    [head, .._] -> if head < 0 { Scope.AAA } else { Scope.BBB }
    [] -> 0
  }
}
"#;
        let tree = syntax(source).unwrap();
        assert_eq!(tree.to_string(), source);
        let mut report = Report::new(&Args {
            complexity: true,
            ..Args::default()
        });
        let mut db = SourceDb::new();
        let file = db.add("src/example.emel", source);
        rules::inspect_syntax(&tree, &mut report, |range| {
            Place::span(&db, Span::new(file, range))
        });
        assert!(report.diagnostics.is_empty());
        let rows = report.complexity.unwrap();
        assert_eq!(rows[0].decisions, 2);
        assert_eq!(
            rows[0].location.start.as_ref().unwrap().byte,
            source.find("value").unwrap()
        );
        assert!(syntax("fn broken(").is_none());
    }
}
