//! Compare two independently typechecked programs. Snapshots own only
//! locations, structural keys, and facts, never parser or compiler handles.
mod compatibility;
mod evidence;
mod impact;
pub(super) mod interface;
pub(crate) mod policy;
pub(crate) mod replay;

use super::{Context, flow::Index, functions::Function, metrics};
use crate::{
    report::{Finding, Place, Report},
    rule::Rule::*,
};
use emela_resolve::hir::DefId;
use emela_syntax::ast::AstNode;
use evidence::Check;
use interface::{Export, symbol};
use std::collections::{BTreeMap, HashMap, HashSet};

struct Body {
    at: Place,
    impact: impact::Facts,
    fingerprint: String,
    decisions: usize,
    test: bool,
    unreachable: bool,
    checks: Vec<Check>,
    suppressed: Vec<(String, Place)>,
}

pub(crate) struct Snapshot {
    files: HashSet<String>,
    functions: BTreeMap<String, Body>,
    exports: BTreeMap<String, Export>,
    declarations: BTreeMap<String, Place>,
    modules: HashSet<String>,
    clients: BTreeMap<String, replay::Client>,
    pub(crate) environment: Option<replay::Environment>,
}

fn reachable(mut todo: Vec<DefId>, edges: &HashMap<DefId, Vec<DefId>>) -> HashSet<DefId> {
    let mut seen = HashSet::new();
    while let Some(def) = todo.pop() {
        if seen.insert(def)
            && let Some(next) = edges.get(&def)
        {
            todo.extend_from_slice(next);
        }
    }
    seen
}

pub(super) fn capture(
    ctx: &Context<'_>,
    fns: &[Function<'_>],
    ix: &Index,
    collect_clients: bool,
) -> Snapshot {
    let mut edges = HashMap::new();
    let mut owned = HashSet::new();
    let mut roots = Vec::new();
    let mut direct = HashMap::new();
    for f in fns {
        if ctx.hir.defs[f.def].is_pub || !f.ordinary {
            roots.push(f.def);
        }
        let mut refs = Vec::new();
        let mut calls = Vec::new();
        for id in ctx.walk(f.body, true) {
            if let Some(d) = ctx.resolved(id) {
                owned.insert(id);
                refs.push(d);
            }
        }
        for id in ctx.walk(f.body, false) {
            if let Some(d) = ctx.callee(id) {
                calls.push(d);
            }
        }
        edges.insert(f.def, refs);
        direct.insert(f.def, calls);
    }
    // HIR outside standalone functions includes handler ops, initializers,
    // impls, and constants. Treat their references as roots, conservatively.
    for (id, e) in ctx.hir.exprs.iter() {
        if ctx.trees.contains_key(&e.span.module)
            && !owned.contains(&id)
            && let Some(d) = ctx.resolved(id)
        {
            roots.push(d);
        }
    }
    let live = reachable(roots, &edges);
    let tested = reachable(ctx.tests.iter().copied().collect(), &direct);
    let mut functions = BTreeMap::new();
    for f in fns {
        let Some(block) = f.decl.as_ref().and_then(|d| d.body()) else {
            continue;
        };
        let test = ctx.tests.contains(&f.def);
        let mut fingerprint = super::branches::syntax_key(block.syntax());
        for &def in &edges[&f.def] {
            fingerprint.push('|');
            fingerprint.push_str(&symbol(ctx, def));
        }
        let checks = if tested.contains(&f.def) {
            evidence::checks(ctx, ix, f.body)
        } else {
            Vec::new()
        };
        let suppressed = ctx
            .walk(f.body, true)
            .filter_map(|id| evidence::suppression(ctx, id))
            .collect();
        functions.insert(
            symbol(ctx, f.def),
            Body {
                at: ctx.place(f.at),
                impact: impact::collect(ctx, ix, f, tested.contains(&f.def)),
                fingerprint,
                decisions: metrics::score(block.syntax()).decisions,
                test,
                unreachable: !live.contains(&f.def),
                checks,
                suppressed,
            },
        );
    }
    let files = ctx
        .trees
        .keys()
        .map(|&m| {
            let sources = &ctx.analysis.sources;
            sources.display_path(sources[ctx.analysis.files[m]].path())
        })
        .collect();
    Snapshot {
        files,
        functions,
        exports: interface::exports(ctx),
        declarations: ctx
            .trees
            .keys()
            .filter_map(|&m| ctx.hir.modules.get(m))
            .flat_map(|module| module.items.iter().copied())
            .filter_map(|d| Some((symbol(ctx, d), ctx.place(ctx.hir.defs[d].span?))))
            .collect(),
        modules: ctx
            .trees
            .keys()
            .filter_map(|&m| ctx.hir.modules.get(m))
            .map(|module| module.name.to_string())
            .collect(),
        clients: if collect_clients {
            replay::clients(ctx)
        } else {
            BTreeMap::new()
        },
        environment: None,
    }
}

// Only unmatched declarations take part in move detection. Repeated bodies
// deliberately have no preferred partner.
fn unmatched<'a>(from: &'a Snapshot, to: &Snapshot) -> HashMap<(bool, &'a str), Vec<&'a str>> {
    let mut by_body: HashMap<_, Vec<_>> = HashMap::new();
    for (name, f) in &from.functions {
        if !to.functions.contains_key(name) {
            by_body
                .entry((f.test, f.fingerprint.as_str()))
                .or_default()
                .push(name.as_str());
        }
    }
    by_body
}

pub(crate) fn compare(old: Snapshot, new: Snapshot, report: &mut Report) {
    let before = unmatched(&old, &new);
    let after = unmatched(&new, &old);
    let mut moved = HashMap::new();
    let mut matched = HashSet::new();
    for (key, names) in before {
        if let ([from], Some([to])) = (names.as_slice(), after.get(&key).map(Vec::as_slice)) {
            moved.insert(*from, *to);
            matched.insert(*to);
        }
    }
    let mut remaining = HashMap::new();
    for f in new.functions.values() {
        for check in &f.checks {
            *remaining.entry(check.key.as_str()).or_insert(0usize) += 1;
        }
    }
    // Reserve exact matches in the same declaration before accounting for
    // checks moved into helpers, split up, or merged into another test.
    let impact = impact::Comparison::new(&old, &new);
    let mut missing = Vec::new();
    for (name, prev) in &old.functions {
        let current = new
            .functions
            .get(moved.get(name.as_str()).copied().unwrap_or(name));
        if let Some(now) = current {
            impact.check(name, prev, now, report);
            if now.decisions >= 5 && now.decisions >= prev.decisions + 3 {
                report.push(EL506, || {
                    Finding::lint(EL506, now.at.clone())
                        .message(format!(
                            "This function grew from {} decisions to {}.",
                            prev.decisions, now.decisions
                        ))
                        .related("baseline_definition", prev.at.clone())
                });
            }
            if !prev.checks.is_empty() && !now.checks.is_empty() {
                changes(prev, now, &old, &new, report);
            }
        }
        let mut local = HashMap::new();
        for c in current.into_iter().flat_map(|f| &f.checks) {
            *local.entry(c.key.as_str()).or_insert(0usize) += 1;
        }
        let mut gaps = Vec::new();
        for c in &prev.checks {
            if consume(&mut local, &c.key) {
                consume(&mut remaining, &c.key);
            } else {
                gaps.push(c);
            }
        }
        let lost_test = prev.test && !current.is_some_and(|f| f.test || !f.checks.is_empty());
        let count = current.map_or(0, |f| f.checks.len());
        if lost_test || prev.checks.len() > count {
            missing.push((prev, current, lost_test, gaps));
        }
    }
    for (prev, current, lost_test, gaps) in missing {
        let unmoved = gaps
            .iter()
            .filter(|c| !consume(&mut remaining, &c.key))
            .count();
        if !gaps.is_empty() && unmoved == 0 && !(lost_test && current.is_some()) {
            continue;
        }
        report.push(EL502, || {
            if let Some(now) = current {
                let place = gaps.first().map_or(&prev.at, |c| &c.at);
                Finding::lint(EL502, now.at.clone()).related("baseline_verification", place.clone())
            } else {
                Finding::removed(EL502, &prev.at, new.files.contains(&prev.at.path))
            }
        });
    }
    for (name, now) in &new.functions {
        if matched.contains(name.as_str()) {
            continue;
        }
        let prev = old.functions.get(name);
        if prev.is_none() {
            impact::added(now, new.exports.contains_key(name), report);
        }
        if prev.is_none() && now.unreachable {
            report.push(EL505, || Finding::lint(EL505, now.at.clone()));
        }
        let mut existing = HashMap::new();
        for (key, _) in prev.into_iter().flat_map(|f| &f.suppressed) {
            *existing.entry(key.as_str()).or_insert(0usize) += 1;
        }
        for (key, at) in &now.suppressed {
            if !consume(&mut existing, key) {
                report.push(EL503, || {
                    let finding = Finding::lint(EL503, at.clone());
                    if let Some(p) = prev {
                        finding.related("baseline_definition", p.at.clone())
                    } else {
                        finding
                    }
                });
            }
        }
    }
    if report.selected(EL507) || report.any(EL516, EL518) {
        let changes = compatibility::compare(&old, &new, report);
        if report.selected(EL518) && report.complete {
            replay::check(old.clients, new.environment, &changes, report);
        }
    }
}

fn consume(counts: &mut HashMap<&str, usize>, key: &str) -> bool {
    if let Some(count) = counts.get_mut(key)
        && *count > 0
    {
        *count -= 1;
        true
    } else {
        false
    }
}
// Pair equal assertions as a multiset first. Only then compare a single
// remaining old and new expectation on the same resolved call.
fn changes(prev: &Body, now: &Body, old: &Snapshot, new: &Snapshot, report: &mut Report) {
    let mut exact = HashMap::new();
    for (i, c) in now.checks.iter().enumerate() {
        exact
            .entry((&c.key, c.conditional))
            .or_insert_with(Vec::new)
            .push(i);
    }
    let mut used = HashSet::new();
    let mut unmatched = Vec::new();
    for before in &prev.checks {
        if let Some(i) = exact
            .get_mut(&(&before.key, before.conditional))
            .and_then(Vec::pop)
        {
            used.insert(i);
        } else {
            unmatched.push(before);
        }
    }
    let mut by_call: HashMap<&str, Vec<&Check>> = HashMap::new();
    for before in unmatched {
        if let Some(i) = exact
            .get_mut(&(&before.key, !before.conditional))
            .and_then(Vec::pop)
        {
            used.insert(i);
            if !before.conditional {
                report.push(EL501, || {
                    Finding::lint(EL501, now.checks[i].at.clone())
                        .related("baseline_check", before.at.clone())
                });
            }
        } else if let Some(cmp) = &before.comparison {
            by_call.entry(&cmp.call).or_default().push(before);
        }
    }
    let mut updated: HashMap<&str, Vec<&Check>> = HashMap::new();
    for (i, c) in now.checks.iter().enumerate() {
        if !used.contains(&i)
            && let Some(cmp) = &c.comparison
        {
            updated.entry(&cmp.call).or_default().push(c);
        }
    }
    for (call, before) in by_call {
        let ([a], Some([b])) = (before.as_slice(), updated.get(call).map(Vec::as_slice)) else {
            continue;
        };
        let (Some(x), Some(y)) = (&a.comparison, &b.comparison) else {
            continue;
        };
        if y.expected.weaker_than(&x.expected) || (!a.conditional && b.conditional) {
            report.push(EL501, || {
                Finding::lint(EL501, b.at.clone()).related("baseline_check", a.at.clone())
            });
        } else if x.expected.literal() && y.expected.literal() && x.expected != y.expected {
            report.push(EL504, || {
                let mut d = Finding::lint(EL504, y.at.clone())
                    .related("baseline_expectation", x.at.clone());
                if let (Some(o), Some(n)) =
                    (old.functions.get(&x.target), new.functions.get(&y.target))
                    && o.fingerprint != n.fingerprint
                {
                    d = d.related("changed_implementation", n.at.clone());
                }
                d
            });
        }
    }
}
