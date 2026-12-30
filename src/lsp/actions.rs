//! Offer a single versioned edit per explicit quick-fix request. Nothing is
//! applied by this process. Recheck using all review rules, even for --only.
use super::{
    diagnostics::range,
    documents::{self, Documents},
};
use crate::{Args, fix, inspect};
use lsp_types::CodeActionParams;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(super) fn actions(
    docs: &Documents,
    args: &Args,
    experimental: &[String],
    request: CodeActionParams,
) -> Vec<Value> {
    let mut out = Vec::new();
    if request
        .context
        .only
        .as_ref()
        .is_some_and(|kinds| !kinds.iter().any(|kind| kind.as_str() == "quickfix"))
    {
        return out;
    }
    let Some(path) = documents::path(&request.text_document.uri) else {
        return out;
    };
    let Some(doc) = docs.0.get(&path) else {
        return out;
    };
    let mut fs = docs.overlay();
    let root = documents::root(&fs, &path);
    if docs
        .0
        .iter()
        .any(|(p, d)| !d.synced && documents::root(&fs, p) == root)
    {
        return out;
    }
    let mut all = args.clone();
    all.path = Some(root);
    all.fix_dry_run = true;
    all.only.clear();
    all.ignore.clear();
    let before = inspect(&mut all, experimental, &fs);
    if !before.complete {
        return out;
    }
    let Some(plan) = &before.inputs.plan else {
        return out;
    };
    for edit in &plan.edits {
        if edit.path != path
            || args.ignore.contains(&edit.rule)
            || (!args.only.is_empty() && !args.only.contains(&edit.rule))
        {
            continue;
        }
        let desc = edit.rule.describe();
        let Some(span) = range(&doc.index, edit.start, edit.end) else {
            continue;
        };
        if request.range.end < span.start || request.range.start > span.end {
            continue;
        }
        let matching: Vec<_> = request
            .context
            .diagnostics
            .iter()
            .filter(|d| {
                d.source.as_deref() == Some(crate::cli_name())
                    && d.range.start == span.start
                    && matches!(&d.code,Some(lsp_types::NumberOrString::String(s)) if s==desc.id)
            })
            .collect();
        if matching.is_empty() {
            continue;
        }
        let mut new = doc.text.clone();
        if new.get(edit.start..edit.end).is_none() {
            continue;
        }
        new.replace_range(edit.start..edit.end, &edit.replacement);
        fs.set(path.clone(), new.clone());
        let after = inspect(&mut all.clone(), experimental, &fs);
        fs.set(path.clone(), doc.text.clone());
        let count = |r: &crate::Report| r.diagnostics.iter().filter(|d| d.id == desc.id).count();
        if fix::verify(&before, &after, &BTreeMap::from([(path.clone(), new)])).is_err()
            || count(&after) >= count(&before)
        {
            continue;
        }
        let title = match edit.rule {
            crate::Rule::EL207 => "Return the expression directly",
            crate::Rule::EL309 => "Use the original option",
            crate::Rule::EL619 => "Use the original boolean",
            _ => continue,
        };
        out.push(
            json!({"title":format!("{title} ({})",desc.id),"kind":"quickfix",
            "diagnostics":matching, "edit":{"documentChanges":[{
                "textDocument":{"uri":doc.uri,"version":doc.version},
                "edits":[{"range":span,"newText":edit.replacement}]
            }]}}),
        );
    }
    out
}
