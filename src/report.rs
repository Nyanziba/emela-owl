//! One representation for text, JSON, and the CI exit status.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::{self, Write};

use emela_driver::{Diagnostic, HELP_PREFIX, Location, SourceDb, SourceFile, Span};
use line_index::{TextSize, WideEncoding};
use serde::Serialize;

use crate::rule::{Level, Rule};
use crate::{Args, EMELA_REVISION, SCHEMA, VERSION};
use std::path::PathBuf;

// JSON schema 3 and existing CI consumers identify the tool by this value.
// It is independent of the executable name and the LSP display source.
pub(crate) const REPORT_SOURCE: &str = "emela-lint";

#[derive(Debug, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize)]
pub struct Position {
    pub line: u32,
    pub column: usize,
    pub byte: usize,
}

impl Position {
    fn new(source: &SourceFile, offset: TextSize) -> Option<Self> {
        let index = source.line_index();
        let lc = index.to_wide(WideEncoding::Utf32, index.try_line_col(offset)?)?;
        Some(Self {
            line: lc.line + 1,
            column: lc.col as usize + 1,
            byte: usize::from(offset),
        })
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize)]
pub struct Place {
    pub path: String,
    pub start: Option<Position>,
    pub end: Option<Position>,
}

impl Place {
    pub fn span(sources: &SourceDb, span: Span) -> Self {
        let file = &sources[span.file];
        let path = sources.display_path(file.path());
        let positions =
            Position::new(file, span.range.start()).zip(Position::new(file, span.range.end()));
        match positions {
            Some((start, end)) => Self {
                path,
                start: Some(start),
                end: Some(end),
            },
            None => Self::at_path(path),
        }
    }

    pub fn at_path(path: String) -> Self {
        Self {
            path,
            start: None,
            end: None,
        }
    }

    fn text(&self) -> String {
        let mut out = safe(&self.path);
        if let Some(p) = &self.start {
            let _ = write!(out, ":{}:{}", p.line, p.column);
        }
        out
    }
}

#[derive(Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
pub struct Related {
    pub role: &'static str,
    pub location: Place,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Finding {
    pub id: &'static str,
    pub source: &'static str,
    pub level: Level,
    pub blocking: bool,
    pub message: String,
    pub hint: String,
    pub location: Option<Place>,
    pub related: Vec<Related>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<crate::baseline::Status>,
}

impl Finding {
    pub fn lint(rule: Rule, location: Place) -> Self {
        Self {
            location: Some(location),
            ..Self::without_location(rule)
        }
    }

    pub fn without_location(rule: Rule) -> Self {
        let d = rule.describe();
        Self {
            id: d.id,
            source: REPORT_SOURCE,
            level: d.level,
            blocking: d.level == Level::Warning,
            message: d.message.to_owned(),
            hint: d.hint.to_owned(),
            location: None,
            related: Vec::new(),
            fingerprint: None,
            status: None,
        }
    }

    pub fn related(mut self, role: &'static str, location: Place) -> Self {
        self.related.push(Related {
            role,
            location,
            message: None,
        });
        self
    }

    pub fn removed(rule: Rule, old: &Place, present: bool) -> Self {
        let mut finding = Self::lint(rule, Place::at_path(old.path.clone()));
        if !present {
            finding.location = None;
        }
        finding.related("baseline_definition", old.clone())
    }

    pub fn message(mut self, message: String) -> Self {
        self.message = message;
        self
    }

    pub fn hint(mut self, hint: &str) -> Self {
        self.hint = hint.to_owned();
        self
    }

    pub fn error(id: &'static str, message: impl Into<String>, hint: impl Into<String>) -> Self {
        Self {
            id,
            source: "cli",
            level: Level::Error,
            blocking: true,
            message: message.into(),
            hint: hint.into(),
            location: None,
            related: Vec::new(),
            fingerprint: None,
            status: None,
        }
    }

    pub fn compiler(sources: &SourceDb, d: &Diagnostic) -> Self {
        let location = d.location.as_ref().map(|at| match at {
            Location::Span(s) => Place::span(sources, *s),
            Location::Path(p) => Place::at_path(sources.display_path(p)),
            Location::File(f) => Place::at_path(sources.display_path(sources[*f].path())),
        });
        let mut hint = d
            .notes
            .iter()
            .map(|s| s.strip_prefix(HELP_PREFIX).unwrap_or(s))
            .collect::<Vec<_>>()
            .join(" ");
        if hint.is_empty() {
            hint = if d.is_error() {
                "Resolve the compiler error and run the linter again."
            } else {
                "Review the official Emela warning at the indicated location."
            }
            .to_string();
        }
        let related = d
            .labels
            .iter()
            .map(|l| Related {
                role: "compiler_label",
                location: Place::span(sources, l.span),
                message: Some(l.message.clone()),
            })
            .collect();
        Self {
            id: d.code.unwrap_or("EMELA"),
            source: "emela",
            level: if d.is_error() {
                Level::Error
            } else {
                Level::Warning
            },
            blocking: d.is_error(),
            message: d.message.clone(),
            hint,
            location,
            related,
            fingerprint: None,
            status: None,
        }
    }
}

#[derive(Serialize)]
pub struct Official {
    pub mode: &'static str,
    pub ran: bool,
    pub deny: bool,
}

#[derive(Serialize)]
pub struct Baseline {
    pub reference: String,
    pub commit: String,
    pub is_head: bool,
    pub external_dependencies: bool,
}

#[derive(Serialize)]
pub struct Complexity {
    pub location: Place,
    pub name: String,
    pub decisions: usize,
    pub max_nesting: usize,
}

#[derive(Default, Serialize)]
pub(crate) struct Summary {
    total: usize,
    blocking: usize,
    review: usize,
    errors: usize,
    omitted: usize,
}

#[derive(Default)]
pub struct Inputs {
    pub ledger: Option<crate::audit::Ledger>,
    pub base: PathBuf,
    pub single_file: bool,
    pub manifest: Option<String>,
    pub config_path: Option<PathBuf>,
    pub suppression_path: Option<PathBuf>,
    pub compared_baseline: Option<Vec<u8>>,
    pub policy: crate::config::Config,
    pub explicitly_selected: bool,
    pub plan: Option<crate::fix::Plan>,
    pub edit_scope: Option<PathBuf>,
    pub collect_keys: bool,
    pub compare_git: bool,
}

#[derive(Serialize)]
pub struct Report {
    schema_version: u32,
    tool_version: &'static str,
    emela_revision: &'static str,
    pub complete: bool,
    pub exit_code: u8,
    pub files: usize,
    pub compiler_warnings: usize,
    pub official: Official,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selfhost: Option<crate::selfhost::Coverage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audit: Option<crate::audit::Audit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_replay: Option<crate::rules::diff::replay::Coverage>,
    pub active_rules: BTreeSet<Rule>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub unavailable_rules: BTreeMap<Rule, String>,
    #[serde(skip)]
    pub inputs: Inputs,
    pub ignored: BTreeMap<Rule, usize>,
    pub skipped: BTreeMap<Rule, usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baseline: Option<Baseline>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub complexity: Option<Vec<Complexity>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comparison: Option<crate::baseline::Comparison>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixes: Option<crate::fix::Changes>,
    pub(crate) summary: Summary,
    pub diagnostics: Vec<Finding>,
    #[serde(skip)]
    deny_review: bool,
    #[serde(skip)]
    pub reference: Option<String>,
    #[serde(skip)]
    note_no_diff: bool,
    #[serde(skip)]
    note_no_official: bool,
}

impl Report {
    pub fn new(args: &Args) -> Self {
        let review = args.review || args.ai_review || args.deny_review;
        let audit = args.audit();
        let audit_only = args.audit_only();
        let mut unavailable_rules = BTreeMap::new();
        let active_rules = Rule::ALL
            .iter()
            .copied()
            .filter(|r| {
                if r.is_audit() {
                    if !audit && review && args.only.is_empty() {
                        unavailable_rules.insert(
                            *r,
                            "requires --audit-suppressions or [[exception]] in --config (CLI)"
                                .into(),
                        );
                    }
                    return audit
                        && (args.audit_suppressions
                            || !args.policy.exception.is_empty()
                            || !args.only.iter().any(|v| v.is_audit())
                            || args.only.contains(r));
                }
                let enabled = if args.only.is_empty() || audit_only {
                    r.describe().level == Level::Warning
                        || review
                        || (r.requires_diff() && args.diff.is_some())
                        || (!r.requires_diff()
                            && r.config_key().is_some()
                            && args.policy.missing(*r).is_none())
                } else {
                    args.only.contains(r) || (*r == Rule::EL515 && audit && args.diff.is_some())
                };
                if !enabled {
                    return false;
                }
                if r.requires_diff() && args.diff.is_none() {
                    unavailable_rules.insert(*r, "requires --diff".into());
                    return false;
                }
                if let Some(key) = args.policy.missing(*r) {
                    unavailable_rules.insert(*r, format!("requires --config with {key}"));
                    return false;
                }
                true
            })
            .collect();
        Self {
            schema_version: SCHEMA,
            tool_version: VERSION,
            emela_revision: EMELA_REVISION,
            complete: true,
            exit_code: 0,
            files: 0,
            compiler_warnings: 0,
            selfhost: args.selfhost.as_ref().map(|_| Default::default()),
            official: Official {
                mode: args.official_mode(),
                ran: false,
                deny: args.deny_official,
            },
            audit: None,
            api_replay: None,
            active_rules,
            unavailable_rules,
            inputs: Inputs {
                ledger: audit.then(|| crate::audit::Ledger::new(&args.policy.exception)),
                policy: args.policy.clone(),
                config_path: args.config.clone(),
                suppression_path: args.baseline.clone().filter(|_| args.new_only),
                explicitly_selected: !args.only.is_empty() && !audit_only,
                plan: (args.fix || args.fix_dry_run).then(crate::fix::Plan::default),
                edit_scope: args
                    .path
                    .as_deref()
                    .filter(|_| args.fix || args.fix_dry_run)
                    .map(|p| p.canonicalize().unwrap_or_else(|_| p.to_path_buf())),
                collect_keys: args.fix
                    || audit
                    || args.fix_dry_run
                    || args.new_only
                    || args.baseline.is_some()
                    || args.write_baseline.is_some()
                    || args.sarif,
                compare_git: args.new_only && args.baseline.is_none() && args.diff.is_some(),
                ..Inputs::default()
            },
            ignored: args.ignore.iter().map(|r| (*r, 0)).collect(),
            skipped: BTreeMap::new(),
            reference: args.diff.clone(),
            baseline: None,
            comparison: None,
            fixes: None,
            complexity: args.complexity.then(Vec::new),
            note_no_diff: args.selfhost.is_none()
                && args.diff.is_none()
                && review
                && args.only.is_empty(),
            note_no_official: args.selfhost.is_none() && review && args.official_mode() == "off",
            summary: Summary::default(),
            diagnostics: Vec::new(),
            deny_review: args.deny_review,
        }
    }

    pub fn project(&mut self, single: bool) {
        self.inputs.single_file = single;
        if !single {
            return;
        }
        let missing: Vec<_> = self
            .active_rules
            .iter()
            .filter(|r| r.requires_project())
            .copied()
            .collect();
        for rule in missing {
            self.active_rules.remove(&rule);
            self.unavailable_rules
                .insert(rule, "requires a Pome project".to_string());
            if self.inputs.explicitly_selected {
                self.fail(Finding::error(
                    "CLI001",
                    format!("{} requires a Pome project.", rule.describe().id),
                    "Specify the project directory.",
                ));
            }
        }
    }

    pub fn selected(&self, rule: Rule) -> bool {
        self.active_rules.contains(&rule)
    }

    pub fn any(&self, lo: Rule, hi: Rule) -> bool {
        self.active_rules.range(lo..=hi).next().is_some()
    }

    pub fn baseline_errors(&mut self, other: Report) {
        for mut d in other
            .diagnostics
            .into_iter()
            .filter(|d| d.level == Level::Error)
        {
            d.message = format!("Baseline: {}", d.message);
            if let Some(at) = d.location.take() {
                d = d.related("baseline_error", at);
            }
            for label in &mut d.related {
                if label.role == "compiler_label" {
                    label.role = "baseline_compiler_label";
                }
            }
            self.fail(d);
        }
    }

    pub fn push(&mut self, rule: Rule, make: impl FnOnce() -> Finding) {
        if !self.selected(rule) {
            return;
        }
        if let Some(count) = self.ignored.get_mut(&rule) {
            *count += 1;
            if let Some(ledger) = &mut self.inputs.ledger {
                ledger.observe(&make(), Some(crate::audit::Via::Ignore));
            }
            return;
        }
        let mut f = make();
        f.blocking |= self.deny_review;
        self.diagnostics.push(f);
    }

    pub fn fail(&mut self, error: Finding) {
        self.complete = false;
        self.diagnostics.push(error);
    }

    pub fn sort(&mut self) {
        self.diagnostics.sort_by(|a, b| {
            (&a.location, a.id, &a.related, &a.message).cmp(&(
                &b.location,
                b.id,
                &b.related,
                &b.message,
            ))
        });
    }

    pub fn finish(&mut self, limit: Option<usize>) {
        self.sort();
        if let Some(rows) = &mut self.complexity {
            rows.sort_by(|a, b| a.location.cmp(&b.location));
        }
        let s = &mut self.summary;
        *s = Summary::default();
        s.total = self.diagnostics.len();
        for d in &self.diagnostics {
            s.blocking += usize::from(d.blocking);
            s.review += usize::from(d.level == Level::Review);
            s.errors += usize::from(d.level == Level::Error);
        }
        self.exit_code = if !self.complete {
            2
        } else {
            u8::from(s.blocking > 0)
        };
        self.diagnostics.truncate(limit.unwrap_or(usize::MAX));
        s.omitted = s.total - self.diagnostics.len();
    }

    pub fn write(&self, out: &mut impl Write, json: bool) -> io::Result<()> {
        if json {
            serde_json::to_writer(&mut *out, self)?;
            return writeln!(out);
        }
        if let Some(coverage) = &self.selfhost {
            coverage.write(out)?;
        }
        if self.official.mode != "off" {
            let state = if self.official.ran {
                "ran"
            } else {
                "not reached"
            };
            let gate = if self.official.deny {
                "blocking"
            } else {
                "advisory"
            };
            writeln!(
                out,
                "Official Emela {} ({state}) — {} warning(s), {gate}",
                self.official.mode, self.compiler_warnings
            )?;
        } else if self.note_no_official {
            writeln!(
                out,
                "Official warnings not enabled. Use --official to include them."
            )?;
        }
        if let Some(base) = &self.baseline {
            writeln!(
                out,
                "Baseline {} at merge base {}",
                safe(&base.reference),
                base.commit
            )?;
            if base.is_head {
                writeln!(
                    out,
                    "The merge base is HEAD. Only uncommitted changes are compared."
                )?;
            }
            if base.external_dependencies {
                writeln!(
                    out,
                    "External dependencies use the local cache or local replacements."
                )?;
            }
        } else if self.note_no_diff {
            writeln!(
                out,
                "Git comparison not run. Use --diff <REF> to include changes."
            )?;
        }
        if let Some(coverage) = &self.api_replay {
            coverage.write(out)?;
        }
        let mut groups = BTreeMap::<&str, Vec<&str>>::new();
        for (rule, reason) in &self.unavailable_rules {
            if reason == "requires --diff" && self.note_no_diff {
                continue;
            }
            groups.entry(reason).or_default().push(rule.describe().id);
        }
        for (reason, ids) in groups {
            writeln!(out, "Not run {} ({})", ids.join(", "), safe(reason))?;
        }
        if let Some(rows) = &self.complexity {
            for row in rows {
                writeln!(
                    out,
                    "{}: {} — decisions {}, max nesting {}",
                    row.location.text(),
                    safe(&row.name),
                    row.decisions,
                    row.max_nesting
                )?;
            }
        }
        if let Some(changes) = &self.fixes {
            changes.write(out)?;
        }
        if let Some(c) = &self.comparison {
            writeln!(
                out,
                "Compared with {} — {} new, {} existing, {} resolved, {} unassessed, {} suppressed",
                safe(&c.source),
                c.new,
                c.existing,
                c.resolved,
                c.unassessed,
                c.suppressed
            )?;
        }
        if let Some(audit) = &self.audit {
            audit.write(out)?;
        }
        for d in &self.diagnostics {
            if let Some(status) = &d.status {
                write!(out, "[{}] ", status.label())?;
            }
            if let Some(at) = &d.location {
                write!(out, "{}: ", at.text())?;
            }
            let level = match d.level {
                Level::Review if d.blocking => "review (blocking)",
                Level::Review => "review",
                Level::Warning => "warning",
                Level::Error => "error",
            };
            writeln!(out, "{level}[{}] {}", d.id, safe(&d.message))?;
            for r in &d.related {
                write!(out, "  {}: {}", r.role.replace('_', " "), r.location.text())?;
                if let Some(label) = &r.message {
                    write!(out, " {}", safe(label))?;
                }
                writeln!(out)?;
            }
            writeln!(out, "  help: {}", safe(&d.hint))?;
        }
        if !self.complete {
            writeln!(out, "Inspection incomplete.")?;
        }
        let s = &self.summary;
        writeln!(
            out,
            "{} file(s), {} diagnostic(s), {} blocking, {} omitted",
            self.files, s.total, s.blocking, s.omitted
        )?;
        for (id, n) in &self.ignored {
            writeln!(out, "Ignored {}: {n}", id.describe().id)?;
        }
        for (id, n) in &self.skipped {
            if *n > 0 && *id != Rule::EL518 {
                writeln!(out, "{}: {n} function(s) skipped", id.describe().id)?;
            }
        }
        if self.compiler_warnings > 0 && self.official.mode == "off" {
            writeln!(
                out,
                "{} compiler warning(s) omitted. Run emela check for details.",
                self.compiler_warnings
            )?;
        }
        Ok(())
    }
}

// Keep each diagnostic on one terminal line, including paths supplied by a project.
pub(crate) fn safe(s: &str) -> String {
    let mut text = String::new();
    for c in s.chars() {
        if c.is_control() {
            text.extend(c.escape_default())
        } else {
            text.push(c)
        }
    }
    text
}
