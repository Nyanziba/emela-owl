//! A portable multiset, scoped to the selected static rules and frontend.
//! A source change can move or duplicate a finding without moving its peers.
use crate::{
    Args, EMELA_REVISION, Rule, output,
    report::{Finding, Report},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path};

type Counts = BTreeMap<(Rule, String), usize>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    version: u32,
    emela_revision: String,
    entries: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: Rule,
    fingerprint: String,
    count: usize,
}

#[derive(Debug, Serialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    New,
    Existing,
}
impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Existing => "existing",
        }
    }
}

#[derive(Serialize, Default)]
pub struct Comparison {
    pub source: String,
    pub new: usize,
    pub existing: usize,
    pub resolved: usize,
    pub unassessed: usize,
    pub suppressed: usize,
}

fn decode(bytes: &[u8]) -> Result<Counts, String> {
    let saved: Saved = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if saved.version != 1 || saved.emela_revision != EMELA_REVISION {
        return Err("version or Emela revision differs from this build".into());
    }
    let mut counts = Counts::new();
    let mut total = 0usize;
    for Entry {
        id,
        fingerprint,
        count,
    } in saved.entries
    {
        total = total.checked_add(count).ok_or("count overflow")?;
        if count == 0
            || fingerprint.len() != 64
            || !fingerprint
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || !id.can_baseline()
            || counts.insert((id, fingerprint), count).is_some()
        {
            return Err("invalid or repeated baseline entry".into());
        }
    }
    Ok(counts)
}

// Compare just the counts for an explicitly selected, versioned suppression
// file. A static baseline must never silence this change-review finding.
pub(crate) fn widened(before: Option<&str>, after: &str) -> Result<usize, String> {
    let old = before
        .map(|s| decode(s.as_bytes()))
        .transpose()?
        .unwrap_or_default();
    let new = decode(after.as_bytes())?;
    Ok(new
        .into_iter()
        .map(|(k, n)| n.saturating_sub(old.get(&k).copied().unwrap_or_default()))
        .sum())
}

fn selected(report: &Report, id: Rule) -> bool {
    report.selected(id) && !report.ignored.contains_key(&id) && id.can_baseline()
}
fn key(d: &Finding) -> Option<(Rule, String)> {
    let rule = d.id.parse::<Rule>().ok()?;
    (d.source == crate::report::REPORT_SOURCE && rule.can_baseline())
        .then_some((rule, d.fingerprint.clone()?))
}

pub fn counts(report: &Report) -> Counts {
    let mut counts = Counts::new();
    for key in report.diagnostics.iter().filter_map(key) {
        *counts.entry(key).or_default() += 1;
    }
    counts
}

fn compare(source: String, mut previous: Counts, report: &mut Report, new_only: bool) {
    report.sort();
    previous.retain(|(id, _), _| selected(report, *id));
    let mut stats = Comparison {
        source,
        ..Comparison::default()
    };
    report.diagnostics.retain_mut(|d| {
        let Some(key) = key(d) else { return true };
        if let Some(left) = previous.get_mut(&key)
            && *left > 0
        {
            *left -= 1;
            d.status = Some(Status::Existing);
            stats.existing += 1;
            if new_only {
                if let Some(ledger) = &mut report.inputs.ledger {
                    ledger.observe(
                        d,
                        (!report.inputs.compare_git).then_some(crate::audit::Via::Baseline),
                    );
                }
                stats.suppressed += 1;
                return false;
            }
        } else {
            d.status = Some(Status::New);
            stats.new += 1;
        }
        true
    });
    for ((id, _), n) in previous {
        if report.skipped.get(&id).is_some_and(|n| *n != 0) {
            stats.unassessed += n;
        } else {
            stats.resolved += n;
        }
    }
    report.comparison = Some(stats);
}

fn save(path: &Path, report: &Report) -> Result<(), String> {
    let mut counts = counts(report);
    let old = match path.symlink_metadata() {
        Ok(metadata) if !metadata.is_file() => return Err("expected a regular file".into()),
        Ok(_) => {
            let bytes = fs::read(path).map_err(|e| e.to_string())?;
            // Never replace unrelated data, or forget inactive rules during a partial update.
            let prior = decode(&bytes)?;
            counts.extend(
                prior
                    .into_iter()
                    .filter(|((id, _), _)| !selected(report, *id)),
            );
            Some(bytes)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    let saved = Saved {
        version: 1,
        emela_revision: EMELA_REVISION.into(),
        entries: counts
            .into_iter()
            .map(|((id, fingerprint), count)| Entry {
                id,
                fingerprint,
                count,
            })
            .collect(),
    };
    let mut bytes = serde_json::to_vec_pretty(&saved).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    let file = output::stage(path, &bytes).map_err(|e| e.to_string())?;
    if let Some(original) = old {
        output::replace(path, &original, file).map_err(|e| e.to_string())?;
    } else {
        file.persist_noclobber(path)
            .map_err(|e| e.error.to_string())?;
    }
    Ok(())
}

fn error(message: impl ToString) -> Finding {
    Finding::error(
        "BASE001",
        format!("Baseline: {}", message.to_string()),
        "Use --write-baseline with a complete inspection, the same Emela version and a dedicated file.",
    )
}

pub fn against_git(historical: &Report, report: &mut Report) {
    if !historical.complete || !report.complete {
        report.fail(error(
            "some functions could not be checked on one side of the comparison",
        ));
        return;
    }
    let Some(base) = &report.baseline else { return };
    compare(base.commit.clone(), counts(historical), report, true);
}

pub fn process(args: &Args, report: &mut Report) {
    if !report.complete || (args.baseline.is_none() && args.write_baseline.is_none()) {
        return;
    }
    if let Some(path) = &args.write_baseline
        && let Err(e) = save(path, report)
    {
        report.fail(error(format!("{}: {e}", path.display())));
    }
    if let Some(path) = &args.baseline {
        // EL515 and suppression must agree even if a writer replaces the
        // baseline between Git inspection and finalizing this report.
        match report
            .inputs
            .compared_baseline
            .take()
            .map_or_else(|| fs::read(path), Ok)
            .map_err(|e| e.to_string())
            .and_then(|bytes| decode(&bytes))
        {
            Ok(previous) => compare(path.display().to_string(), previous, report, args.new_only),
            Err(e) => report.fail(error(format!("{}: {e}", path.display()))),
        }
    }
}
