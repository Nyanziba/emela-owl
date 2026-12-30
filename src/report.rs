//! One representation for text, JSON, and the CI exit status.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::{self, Write};

use emela_driver::{Diagnostic, HELP_PREFIX, Location, SourceDb, SourceFile, Span};
use line_index::{TextSize, WideEncoding};
use serde::Serialize;

use crate::rule::{Level, Rule};
use crate::{Args, EMELA_REVISION, SCHEMA, VERSION};

#[derive(Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
pub struct Position {
    line: u32,
    column: usize,
    byte: usize,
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

#[derive(Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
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

    fn at_path(path: String) -> Self {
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
    id: &'static str,
    source: &'static str,
    level: Level,
    blocking: bool,
    message: String,
    hint: String,
    location: Option<Place>,
    related: Vec<Related>,
}

impl Finding {
    pub fn lint(rule: Rule, location: Place) -> Self {
        let d = rule.describe();
        Self {
            id: d.id,
            source: "emela-lint",
            level: d.level,
            blocking: d.level == Level::Warning,
            message: d.message.to_owned(),
            hint: d.hint.to_owned(),
            location: Some(location),
            related: Vec::new(),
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
            hint = "Resolve the compiler error and run the linter again.".to_string();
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
            level: Level::Error,
            blocking: true,
            message: d.message.clone(),
            hint,
            location,
            related,
        }
    }
}

#[derive(Default, Serialize)]
struct Summary {
    total: usize,
    blocking: usize,
    review: usize,
    errors: usize,
    omitted: usize,
}

#[derive(Serialize)]
pub struct Report {
    schema_version: u32,
    tool_version: &'static str,
    emela_revision: &'static str,
    complete: bool,
    pub exit_code: u8,
    pub files: usize,
    pub compiler_warnings: usize,
    active_rules: BTreeSet<Rule>,
    pub ignored: BTreeMap<Rule, usize>,
    pub skipped: BTreeMap<Rule, usize>,
    summary: Summary,
    diagnostics: Vec<Finding>,
    #[serde(skip)]
    deny_review: bool,
}

impl Report {
    pub fn new(args: &Args) -> Self {
        let active_rules = Rule::ALL
            .iter()
            .copied()
            .filter(|r| {
                if args.only.is_empty() {
                    r.describe().level == Level::Warning || args.review || args.deny_review
                } else {
                    args.only.contains(r)
                }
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
            active_rules,
            ignored: args.ignore.iter().map(|r| (*r, 0)).collect(),
            skipped: BTreeMap::new(),
            summary: Summary::default(),
            diagnostics: Vec::new(),
            deny_review: args.deny_review,
        }
    }

    pub fn selected(&self, rule: Rule) -> bool {
        self.active_rules.contains(&rule)
    }

    pub fn push(&mut self, rule: Rule, make: impl FnOnce() -> Finding) {
        if !self.selected(rule) {
            return;
        }
        if let Some(count) = self.ignored.get_mut(&rule) {
            *count += 1;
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

    pub fn finish(&mut self, limit: Option<usize>) {
        self.diagnostics.sort_by(|a, b| {
            (&a.location, a.id, &a.related, &a.message).cmp(&(
                &b.location,
                b.id,
                &b.related,
                &b.message,
            ))
        });
        let s = &mut self.summary;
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
        for d in &self.diagnostics {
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
            if *n > 0 {
                writeln!(out, "{}: {n} function(s) skipped", id.describe().id)?;
            }
        }
        if self.compiler_warnings > 0 {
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
fn safe(s: &str) -> String {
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
