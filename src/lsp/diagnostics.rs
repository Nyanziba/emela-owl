use super::documents::Documents;
use crate::{
    Args, Level, inspect,
    report::{Finding, Place},
};
use emela_driver::{FileSystem, OsFs};
use emela_lsp::{Overlay, path_to_uri, position};
use line_index::LineIndex;
use lsp_server::Notification;
use lsp_types::{Range, Uri};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub(super) fn publish(uri: &Uri, version: Option<i32>, diagnostics: Vec<Value>) -> Notification {
    let mut params = json!({"uri":uri,"diagnostics":diagnostics});
    if let Some(version) = version {
        params["version"] = json!(version);
    }
    Notification::new("textDocument/publishDiagnostics".into(), params)
}

pub(super) fn range(index: &LineIndex, start: usize, end: usize) -> Option<Range> {
    let start = start.try_into().ok()?;
    let end = end.try_into().ok()?;
    if start > end
        || end > index.len()
        || index.try_line_col(start).is_none()
        || index.try_line_col(end).is_none()
    {
        return None;
    }
    Some(Range::new(position(index, start), position(index, end)))
}
fn span(index: &LineIndex, at: &Place) -> Option<Range> {
    range(index, at.start.as_ref()?.byte, at.end.as_ref()?.byte)
}

struct Related<'a> {
    docs: &'a Documents,
    overlay: &'a Overlay<OsFs>,
    indices: BTreeMap<PathBuf, LineIndex>,
}
impl Related<'_> {
    fn get(&mut self, root: &Path, at: &Place) -> Option<Value> {
        let path = root.join(&at.path);
        let (uri, index) = if let Some(doc) = self.docs.0.get(&path) {
            (doc.uri.clone(), &doc.index)
        } else {
            if !self.indices.contains_key(&path) {
                let text = self.overlay.read_to_string(&path).ok()?;
                self.indices.insert(path.clone(), LineIndex::new(&text));
            }
            (path_to_uri(&path)?, self.indices.get(&path)?)
        };
        Some(json!({"uri":uri,"range":span(index,at).unwrap_or_default()}))
    }
}

fn diagnostic(d: &Finding, range: Range) -> Value {
    let severity = match d.level {
        Level::Error => 1,
        Level::Warning => 2,
        Level::Review if d.blocking => 2,
        Level::Review => 3,
    };
    let source = if d.source == "emela" {
        "emela"
    } else {
        crate::cli_name()
    };
    json!({"range":range,"severity":severity,"code":d.id,"source":source,
        "message":format!("{}\n{}",d.message,d.hint)})
}

fn incomplete(text: impl AsRef<str>) -> Value {
    json!({"range":Range::default(),"severity":3,"code":"LINT_INCOMPLETE",
        "source":crate::cli_name(),"message":text.as_ref()})
}

pub(super) fn check(
    args: &Args,
    experimental: &[String],
    docs: &Documents,
    compiler: bool,
    related: bool,
) -> Vec<Notification> {
    let overlay = docs.overlay();
    let mut cache = Related {
        docs,
        overlay: &overlay,
        indices: BTreeMap::new(),
    };
    let mut by_file = BTreeMap::<&Path, Vec<Value>>::new();
    for (root, paths) in docs.groups(&overlay) {
        let anchor = paths[0];
        if let Some(path) = paths.iter().find(|p| !docs.0[**p].synced) {
            by_file.entry(path).or_default().push(incomplete(
                "Invalid document change. Save or reopen the file to resynchronize.",
            ));
            continue;
        }
        let mut request = args.clone();
        request.path = Some(root);
        let report = inspect(&mut request, experimental, &overlay);
        let mut incomplete_message = None;
        for d in &report.diagnostics {
            if d.source == "emela" && d.level == Level::Error && !compiler {
                incomplete_message.get_or_insert(
                    "Lint paused until the Emela compiler errors are resolved.".into(),
                );
                continue;
            }
            let path = d
                .location
                .as_ref()
                .map(|at| report.inputs.base.join(&at.path));
            let target = match path.as_deref().and_then(|p| docs.0.get_key_value(p)) {
                Some((path, doc)) if paths.contains(&path.as_path()) => {
                    let location = d
                        .location
                        .as_ref()
                        .and_then(|at| span(&doc.index, at))
                        .unwrap_or_default();
                    (path.as_path(), location)
                }
                _ if d.level == Level::Error => {
                    incomplete_message.get_or_insert_with(|| {
                        format!("Lint incomplete ({}): {}", d.id, d.message)
                    });
                    continue;
                }
                _ => continue,
            };
            let mut value = diagnostic(d, target.1);
            if related {
                let others=d.related.iter().filter_map(|r|{
                    let location=cache.get(&report.inputs.base,&r.location)?;
                    Some(json!({"location":location,"message":r.message.as_deref().unwrap_or(r.role)}))
                }).collect::<Vec<_>>();
                if !others.is_empty() {
                    value["relatedInformation"] = Value::Array(others);
                }
            }
            by_file.entry(target.0).or_default().push(value);
        }
        if let Some(message) = incomplete_message {
            by_file.entry(anchor).or_default().push(incomplete(message));
        }
    }
    docs.0
        .iter()
        .map(|(path, doc)| {
            let mut rows = by_file.remove(path.as_path()).unwrap_or_default();
            rows.sort_by_cached_key(|v| {
                (
                    v["range"]["start"]["line"].as_u64(),
                    v["range"]["start"]["character"].as_u64(),
                    v["code"].to_string(),
                )
            });
            publish(&doc.uri, Some(doc.version), rows)
        })
        .collect()
}
