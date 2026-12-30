//! SARIF 2.1.0 uses one-based, half-open Unicode code-point positions here.
//! Historical spans are evidence, not annotations on today's source.
use crate::{
    EMELA_REVISION, Level, Rule, VERSION,
    report::{Finding, Place, Report},
};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, Write},
};

fn level(l: Level) -> &'static str {
    match l {
        Level::Error => "error",
        Level::Warning => "warning",
        Level::Review => "note",
    }
}

fn location(at: &Place) -> Value {
    const PATH: &percent_encoding::AsciiSet = &NON_ALPHANUMERIC
        .remove(b'/')
        .remove(b'-')
        .remove(b'_')
        .remove(b'~')
        .remove(b'.');
    let uri = utf8_percent_encode(&at.path, PATH).to_string();
    let mut physical = json!({"artifactLocation":{"uri":uri}});
    if let (Some(a), Some(b)) = (&at.start, &at.end) {
        physical["region"] = json!({"startLine":a.line,"startColumn":a.column,"endLine":b.line,"endColumn":b.column});
    }
    json!({"physicalLocation":physical})
}

fn result(d: &Finding, index: usize) -> Value {
    let mut value = json!({
        "ruleId": d.id, "ruleIndex":index, "level":level(d.level),
        "message":{"text":format!("{}\n{}", d.message,d.hint)},
        "properties":{"blocking":d.blocking,"source":d.source}
    });
    if let Some(at) = &d.location {
        value["locations"] = json!([location(at)]);
    }
    if let Some(fp) = &d.fingerprint {
        value["partialFingerprints"] = json!({"emelaLint/v1":fp});
    }
    if let Some(status) = d.status {
        value["baselineState"] = json!(match status {
            crate::baseline::Status::New => "new",
            crate::baseline::Status::Existing => "unchanged",
        });
    }
    let (mut related, mut history) = (Vec::new(), Vec::new());
    for r in &d.related {
        if r.role.starts_with("baseline_") {
            history.push(r);
        } else {
            let mut loc = location(&r.location);
            loc["id"] = json!(related.len() + 1);
            loc["message"] = json!({"text":r.message.as_deref().unwrap_or(r.role)});
            related.push(loc);
        }
    }
    if !related.is_empty() {
        value["relatedLocations"] = Value::Array(related);
    }
    if !history.is_empty() {
        value["properties"]["historicalLocations"] = json!(history);
    }
    value
}

pub fn write(out: &mut impl Write, report: &Report) -> io::Result<()> {
    let mut rules = BTreeMap::new();
    for rule in &report.active_rules {
        let r = rule.describe();
        rules.insert(
            r.id,
            json!({
                "id":r.id, "name":r.name, "shortDescription":{"text":r.message},
                "help":{"text":r.hint},"defaultConfiguration":{"level":level(r.level)}
            }),
        );
    }
    for d in &report.diagnostics {
        rules.entry(d.id).or_insert_with(||{
            let name=d.id.parse::<Rule>().map(|r|r.describe().name).unwrap_or(d.source);
            json!({"id":d.id,"name":name,"shortDescription":{"text":d.message},"help":{"text":d.hint}})
        });
    }
    let indices: BTreeMap<_, _> = rules.keys().enumerate().map(|(i, &id)| (id, i)).collect();
    let results = report
        .diagnostics
        .iter()
        .map(|d| result(d, indices[d.id]))
        .collect::<Vec<_>>();
    let log = json!({
        "$schema":"https://json.schemastore.org/sarif-2.1.0.json",
        "version":"2.1.0",
        "runs":[{
            "tool":{"driver":{"name":crate::report::REPORT_SOURCE,"fullName":"Emela Owl","informationUri":env!("CARGO_PKG_REPOSITORY"),"version":VERSION,"rules":rules.into_values().collect::<Vec<_>>()}},
            "columnKind":"unicodeCodePoints",
            "invocations":[{"executionSuccessful":report.complete,"exitCode":report.exit_code}],
            "properties":{"emelaRevision":EMELA_REVISION,"files":report.files,"compilerWarnings":report.compiler_warnings,
                "summary":report.summary,"ignored":report.ignored,"skipped":report.skipped,"official":report.official,
                "unavailableRules":report.unavailable_rules,"baseline":report.baseline,"comparison":report.comparison,
                "complexity":report.complexity,"audit":report.audit,"apiReplay":report.api_replay},
            "results":results
        }]
    });
    serde_json::to_writer(&mut *out, &log)?;
    writeln!(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escape_artifact_paths() {
        let at = Place::at_path("src/日本 #one.emel".into());
        assert_eq!(
            location(&at)["physicalLocation"]["artifactLocation"]["uri"],
            "src/%E6%97%A5%E6%9C%AC%20%23one.emel"
        );
    }
}
