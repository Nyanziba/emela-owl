//! Audit existing exclusions. Metadata never grants a suppression. Review
//! counts use all findings, including ones removed before display or gating.
use crate::{
    Args, EMELA_REVISION, Rule, config,
    report::{Finding, Place, Report, safe},
};
use serde::{Deserialize, Deserializer, Serialize, de};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Write},
};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Via {
    Ignore,
    Baseline,
}

impl Via {
    fn flag(self) -> &'static str {
        match self {
            Self::Ignore => "--ignore",
            Self::Baseline => "--baseline --new-only",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exception {
    via: Via,
    id: Rule,
    path: String,
    fingerprint: Option<String>,
    emela_revision: Option<String>,
    #[serde(default)]
    reason: String,
    #[serde(default, deserialize_with = "date")]
    expires: Option<String>,
    max_count: usize,
}

// Accept a TOML calendar date or its quoted ISO spelling, never a timestamp.
fn date<'de, D: Deserializer<'de>>(de: D) -> Result<Option<String>, D::Error> {
    let value = toml::Value::deserialize(de)?;
    let when: toml::value::Datetime = match value {
        toml::Value::String(s) => s.parse().map_err(de::Error::custom)?,
        toml::Value::Datetime(d) => d,
        _ => return Err(de::Error::custom("expected a YYYY-MM-DD expiry")),
    };
    match (when.date, when.time, when.offset) {
        (Some(d), None, None) if d.year > 0 => Ok(Some(d.to_string())),
        _ => Err(de::Error::custom("expected a YYYY-MM-DD expiry")),
    }
}

pub fn today() -> String {
    time::OffsetDateTime::now_utc().date().to_string()
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
struct Key {
    via: Via,
    id: Rule,
    path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fingerprint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    emela_revision: Option<String>,
}

impl Exception {
    fn key(&self) -> Key {
        Key {
            via: self.via,
            id: self.id,
            path: Some(self.path.clone()),
            fingerprint: self.fingerprint.clone(),
            emela_revision: self.emela_revision.clone(),
        }
    }
}

pub fn validate(entries: &[Exception]) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    let hex = |s: &str, len: usize| {
        s.len() == len
            && s.bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    };
    for entry in entries {
        if entry.id.is_audit() || entry.id == Rule::EL515 {
            return Err("an exception cannot authorize suppressing the audit itself".into());
        }
        if entry.max_count == 0 || !config::relative(&entry.path) || entry.path.ends_with('/') {
            return Err(
                "each exception needs a positive max_count and an exact relative file path".into(),
            );
        }
        match entry.via {
            Via::Ignore if entry.fingerprint.is_some() || entry.emela_revision.is_some() => {
                return Err("ignore exceptions are scoped by id and path only".into());
            }
            Via::Baseline
                if !entry.id.can_baseline()
                    || !entry.fingerprint.as_deref().is_some_and(|s| hex(s, 64))
                    || !entry.emela_revision.as_deref().is_some_and(|s| hex(s, 40)) =>
            {
                return Err(
                    "baseline exceptions require a static rule, fingerprint and emela_revision"
                        .into(),
                );
            }
            _ => {}
        }
        if !seen.insert(entry.key()) {
            return Err("duplicate exception for the same exclusion".into());
        }
    }
    Ok(())
}

// Removing the last entry also disables implicit auditing. New scopes must
// always be reviewed, even if the new exception is internally well formed.
pub fn relaxed(before: &[Exception], after: &[Exception]) -> bool {
    let old: BTreeMap<_, _> = before.iter().map(|e| (e.key(), e)).collect();
    (!old.is_empty() && after.is_empty())
        || after.iter().any(|new| {
            old.get(&new.key()).is_none_or(|prev| {
                new.max_count > prev.max_count
                    || new.expires > prev.expires
                    || (prev.expires.is_some() && new.expires.is_none())
                    || (!prev.reason.trim().is_empty() && new.reason.trim().is_empty())
            })
        })
}

#[derive(Default)]
struct Count {
    matched: usize,
    suppressed: usize,
    first: Option<(Place, bool)>,
}

#[derive(Default)]
pub struct Ledger {
    counts: BTreeMap<Key, Count>,
    pub checked: BTreeSet<String>,
    pub policy_compared: bool,
    pub baseline_compared: bool,
}

impl Ledger {
    pub fn new(entries: &[Exception]) -> Self {
        Self {
            counts: entries
                .iter()
                .map(|c| (c.key(), Count::default()))
                .collect(),
            ..Self::default()
        }
    }

    pub fn observe(&mut self, d: &Finding, hidden: Option<Via>) {
        let Ok(id) = d.id.parse::<Rule>() else { return };
        if d.source != crate::report::REPORT_SOURCE || id.is_audit() || id == Rule::EL515 {
            return;
        }
        let at = d.location.as_ref().map(|p| (p, false)).or_else(|| {
            d.related
                .iter()
                .find(|r| r.role.starts_with("baseline_"))
                .map(|r| (&r.location, true))
        });
        let path = at.map(|(p, _)| p.path.clone());
        let mut record = |via, fingerprint, emela_revision| {
            let key = Key {
                via,
                id,
                path: path.clone(),
                fingerprint,
                emela_revision,
            };
            // Only suppressed findings and declared exceptions need storage.
            // In particular, don't accumulate every distinct fingerprint.
            let row = if hidden == Some(via) {
                self.counts.entry(key).or_default()
            } else if let Some(row) = self.counts.get_mut(&key) {
                row
            } else {
                return;
            };
            row.matched += 1;
            if hidden == Some(via) {
                row.suppressed += 1;
            }
            if row.first.is_none() {
                row.first = at.map(|(p, old)| (p.clone(), old));
            }
        };
        record(Via::Ignore, None, None);
        if id.can_baseline()
            && let Some(fp) = &d.fingerprint
        {
            record(
                Via::Baseline,
                Some(fp.clone()),
                Some(EMELA_REVISION.to_owned()),
            );
        }
    }
}

#[derive(Serialize)]
pub struct Audit {
    date: String,
    policy_compared: bool,
    baseline_compared: bool,
    suppressed: usize,
    entries: Vec<Entry>,
}

#[derive(Serialize)]
struct Entry {
    #[serde(flatten)]
    key: Key,
    matched: usize,
    suppressed: usize,
    reason: Option<String>,
    expires: Option<String>,
    max_count: Option<usize>,
    status: &'static str,
    issues: Vec<Rule>,
}

impl Audit {
    pub fn write(&self, out: &mut impl Write) -> io::Result<()> {
        writeln!(
            out,
            "Suppression audit on {} UTC — {} suppressed, {} scope(s)",
            self.date,
            self.suppressed,
            self.entries.len()
        )?;
        if !self.policy_compared {
            writeln!(
                out,
                "Exception changes not compared. Use --diff with an in-repository policy."
            )?;
        }
        if !self.baseline_compared && self.entries.iter().any(|e| e.key.via == Via::Baseline) {
            writeln!(out, "Saved baseline changes not compared.")?;
        }
        for e in &self.entries {
            write!(
                out,
                "  {} {} {} — {}, {} suppressed of {} matched",
                e.key.via.flag(),
                e.key.id.describe().id,
                safe(e.key.path.as_deref().unwrap_or("(all files)")),
                e.status,
                e.suppressed,
                e.matched
            )?;
            if let Some(n) = e.max_count {
                write!(out, ", limit {n}")?;
            }
            if let Some(date) = &e.expires {
                write!(out, ", through {date}")?;
            }
            if let Some(reason) = &e.reason {
                write!(out, ", {}", safe(reason))?;
            }
            if let Some(fp) = &e.key.fingerprint {
                write!(out, " ({fp})")?;
            }
            writeln!(out)?;
        }
        Ok(())
    }
}

fn evaluate(
    key: Key,
    declaration: Option<&Exception>,
    count: &Count,
    assessed: bool,
    today: &str,
) -> Entry {
    let reason = declaration
        .map(|c| c.reason.trim().to_owned())
        .filter(|s| !s.is_empty());
    let expires = declaration.and_then(|c| c.expires.clone());
    let max_count = declaration.map(|c| c.max_count);
    let mut issues = Vec::new();
    if count.suppressed > 0 || (assessed && declaration.is_some()) {
        if reason.is_none() || expires.is_none() {
            issues.push(Rule::EL701);
        }
        if expires.as_deref().is_some_and(|d| d < today) {
            issues.push(Rule::EL702);
        }
        if max_count.is_some_and(|n| count.suppressed > n) {
            issues.push(Rule::EL703);
        }
    }
    let status = if !assessed {
        "unassessed"
    } else if count.suppressed > 0 {
        "suppressed"
    } else if count.matched > 0 {
        "matched"
    } else {
        issues.push(Rule::EL704);
        "unused"
    };
    Entry {
        key,
        matched: count.matched,
        suppressed: count.suppressed,
        reason,
        expires,
        max_count,
        status,
        issues,
    }
}

fn finding(rule: Rule, row: &Entry, count: &Count) -> Finding {
    let scope = format!(
        "{} {} ({}, {} suppressed)",
        row.key.via.flag(),
        row.key.id.describe().id,
        row.key.path.as_deref().unwrap_or("all files"),
        row.suppressed
    );
    let mut f =
        Finding::without_location(rule).message(format!("{} {scope}.", rule.describe().message));
    if let Some((at, old)) = &count.first {
        if *old {
            f = f.related("baseline_suppression", at.clone());
        } else {
            f.location = Some(at.clone());
        }
    } else if let Some(path) = &row.key.path {
        f.location = Some(Place::at_path(path.clone()));
    }
    f
}

// Run once, after both kinds of baseline comparison and before --limit.
// Keep a policy declaration that merely describes a visible finding distinct
// from one for which no finding remains.
pub fn process(args: &Args, report: &mut Report) {
    if !report.complete {
        return;
    }
    let Some(mut ledger) = report.inputs.ledger.take() else {
        return;
    };
    for finding in &report.diagnostics {
        ledger.observe(finding, None);
    }
    let declarations: BTreeMap<_, _> = args.policy.exception.iter().map(|c| (c.key(), c)).collect();
    for (&id, &n) in &report.ignored {
        if n == 0
            && !declarations
                .keys()
                .any(|k| k.id == id && k.via == Via::Ignore)
        {
            ledger
                .counts
                .entry(Key {
                    via: Via::Ignore,
                    id,
                    path: None,
                    fingerprint: None,
                    emela_revision: None,
                })
                .or_default();
        }
    }
    let mut audit = Audit {
        date: today(),
        policy_compared: ledger.policy_compared,
        baseline_compared: ledger.baseline_compared,
        suppressed: 0,
        entries: Vec::new(),
    };
    for (key, count) in ledger.counts {
        let declaration = declarations.get(&key).copied();
        let assessed = report.selected(key.id)
            && report.skipped.get(&key.id).is_none_or(|n| *n == 0)
            && key
                .emela_revision
                .as_deref()
                .is_none_or(|rev| rev == EMELA_REVISION)
            && !(key.via == Via::Baseline && report.ignored.contains_key(&key.id))
            && (count.matched > 0 || key.path.as_ref().is_none_or(|s| ledger.checked.contains(s)));
        let row = evaluate(key, declaration, &count, assessed, &audit.date);
        for &rule in &row.issues {
            report.push(rule, || finding(rule, &row, &count));
        }
        audit.suppressed += row.suppressed;
        audit.entries.push(row);
    }
    if args.audit_only() {
        report.diagnostics.retain(|d| {
            d.source != crate::report::REPORT_SOURCE
                || d.id
                    .parse::<Rule>()
                    .is_ok_and(|r| r.is_audit() || r == Rule::EL515)
        });
    }
    report.audit = Some(audit);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utc_expiry_is_inclusive_and_leap_dates_are_checked() {
        let cfg=config::Config::parse("[[exception]]\nvia='ignore'\nid='EL001'\npath='src/lib.emel'\nreason='mock'\nexpires=2028-02-29\nmax_count=1").unwrap();
        let e = &cfg.exception[0];
        let count = Count {
            matched: 1,
            suppressed: 1,
            first: None,
        };
        assert!(
            evaluate(e.key(), Some(e), &count, true, "2028-02-29")
                .issues
                .is_empty()
        );
        assert_eq!(
            evaluate(e.key(), Some(e), &count, true, "2028-03-01").issues,
            [Rule::EL702]
        );
    }
}
