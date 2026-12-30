//! Classify changes to exported names, independently of which diagnostics
//! the caller selected. EL518 only replays specifically classified changes.
use super::Snapshot;
use crate::{
    report::{Finding, Place, Report},
    rule::Rule::{self, *},
};
use std::collections::BTreeMap;

pub(super) struct Change {
    pub name: String,
    pub before: Place,
    pub current: Option<Place>,
}

impl Change {
    pub(super) fn finding(&self, rule: Rule) -> Finding {
        let mut finding = Finding::without_location(rule);
        finding.location.clone_from(&self.current);
        finding.related("baseline_definition", self.before.clone())
    }
}

fn describe(change: &Change, rule: Rule, reasons: Vec<String>, report: &mut Report) -> bool {
    if reasons.is_empty() || !report.selected(rule) {
        return false;
    }
    report.push(rule, || {
        let mut description = reasons[..reasons.len().min(4)].join("; ");
        if reasons.len() > 4 {
            description.push_str(&format!(" (+{} more)", reasons.len() - 4));
        }
        change
            .finding(rule)
            .message(format!("{} — {description}.", change.name))
    });
    !report.ignored.contains_key(&rule)
}

pub(super) fn compare(
    old: &Snapshot,
    new: &Snapshot,
    report: &mut Report,
) -> BTreeMap<String, Change> {
    let mut changes = BTreeMap::new();
    for (key, export) in &old.exports {
        let next = new.exports.get(key);
        if let Some(current) = next
            && export.signature == current.signature
            && export.contract == current.contract
        {
            continue;
        }
        let change = Change {
            name: export.name.clone(),
            before: export.at.clone(),
            current: new.declarations.get(key).cloned().or_else(|| {
                new.files
                    .contains(&export.at.path)
                    .then(|| Place::at_path(export.at.path.clone()))
            }),
        };
        let (removed, changed) = if let Some(current) = next {
            export.contract.changes(&current.contract)
        } else if new.declarations.contains_key(key) {
            (vec!["the declaration is now private".into()], Vec::new())
        } else {
            (
                vec!["the previous public name is no longer exported".into()],
                Vec::new(),
            )
        };
        let specific = !removed.is_empty() || !changed.is_empty();
        let missing = describe(&change, EL516, removed, report);
        let incompatible = describe(&change, EL517, changed, report);
        if !missing && !incompatible {
            report.push(EL507, || change.finding(EL507));
        }
        if !specific {
            continue;
        }
        changes.insert(key.clone(), change);
        // A removed module can fail as early as the import. Do not attribute
        // a module-resolution diagnostic to an arbitrary one of its members.
        if !new.modules.contains(&export.module) {
            changes
                .entry(format!("module:{}", export.module))
                .or_insert_with(|| Change {
                    name: format!("module {}", export.module),
                    before: Place::at_path(export.at.path.clone()),
                    current: None,
                });
        }
    }
    changes
}
