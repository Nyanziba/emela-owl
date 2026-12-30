//! Evidence for change review. Persist symbols and source facts, never
//! numeric compiler IDs. A test reaching a function is not execution coverage.
use super::{
    super::{Context, checks, flow::Index, functions::Function},
    Body, Snapshot,
    interface::symbol,
};
use crate::{
    report::{Finding, Place, Report},
    rule::Rule::*,
};
use emela_resolve::hir::{BinaryOp as Op, ExprId, ExprKind as E, PatKind, Res};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Facts {
    callees: Vec<String>,
    guards: Vec<(Guard, Place)>,
    forwarded: Vec<(String, Vec<Option<usize>>)>,
    defaults: Vec<(String, Place)>,
    uses_input: bool,
    fixed: bool,
    decisions: usize,
    tested: bool,
}
#[derive(PartialEq, Eq, Hash, Clone)]
struct Guard {
    slot: usize,
    condition: String,
}

fn guard(ctx: &Context<'_>, f: &Function<'_>, cond: ExprId, body: ExprId) -> Option<Guard> {
    let stop = ctx.stripped(body);
    let outcome = match ctx.kind(stop) {
        E::Fail(e) => symbol(ctx, ctx.resolved(*e).or_else(|| ctx.callee(*e))?),
        _ if ctx.panic.is_some() && ctx.callee(stop) == ctx.panic => "panic".into(),
        _ => return None,
    };
    let E::Binary { op, lhs, rhs } = *ctx.kind(cond) else {
        return None;
    };
    if !matches!(op, Op::Lt | Op::Le | Op::Gt | Op::Ge | Op::Eq | Op::Ne) {
        return None;
    }
    let (v, op, k) = if ctx.local(lhs).is_some() {
        (ctx.local(lhs)?, op, rhs)
    } else {
        (ctx.local(rhs)?, super::super::logic::reversed(op), lhs)
    };
    let slot = f.item.sig.params.iter().position(|p| p.local == v)?;
    Some(Guard {
        slot,
        condition: format!("{op:?} {:?} {outcome}", ctx.value(k)?),
    })
}

pub(super) fn collect(ctx: &Context<'_>, ix: &Index, f: &Function<'_>, tested: bool) -> Facts {
    let mut facts = Facts {
        tested,
        ..Facts::default()
    };
    let params: HashSet<_> = f.item.sig.params.iter().map(|p| p.local).collect();
    if f.ordinary
        && !params.is_empty()
        && let E::Block(b) = ctx.kind(f.body)
        && let Some(tail) = b.tail.and_then(|t| ix.origin(ctx, t))
    {
        facts.fixed = ctx.constant_fallback(tail);
        let mut pending = vec![tail];
        let mut visited = HashSet::new();
        while let Some(e) = pending.pop() {
            if !visited.insert(e) {
                continue;
            }
            if let Some(v) = ctx.local(e) {
                if params.contains(&v) {
                    facts.uses_input = true;
                    break;
                }
                if let Some(value) = ix.bindings.get(&v) {
                    pending.push(*value);
                }
            } else {
                pending.extend(ctx.children_now(e));
            }
        }
    }
    // An extracted guard is relevant only when this function passes the
    // previous parameter to that helper. A check in an unrelated module
    // cannot validate this input, even if the condition looks identical.
    for e in ctx.children_now(f.body) {
        if let Some(d) = ctx.callee(e)
            && d != f.def
            && ctx.hir.defs[d]
                .span
                .is_some_and(|s| ctx.trees.contains_key(&s.module))
            && let Some(args) = ctx.args(e)
        {
            let slots = args
                .into_iter()
                .map(|a| {
                    let v = ctx.local(ix.origin(ctx, a)?)?;
                    f.item.sig.params.iter().position(|p| p.local == v)
                })
                .collect();
            facts.forwarded.push((symbol(ctx, d), slots));
        }
    }
    for e in ctx.walk(f.body, false) {
        if let Some(d) = ctx.callee(e)
            && ctx.hir.defs[d]
                .span
                .is_some_and(|s| ctx.trees.contains_key(&s.module))
        {
            facts.callees.push(symbol(ctx, d));
        }
        match ctx.kind(e) {
            E::If {
                cond, then_branch, ..
            } => {
                facts.decisions += 1;
                if let Some(key) = guard(ctx, f, *cond, *then_branch) {
                    facts.guards.push((key, ctx.place(ctx.expr_span(*cond))));
                }
            }
            E::Binary {
                op: Op::And | Op::Or,
                ..
            } => facts.decisions += 1,
            E::Match { arms, .. } if ctx.real_match(e) => {
                facts.decisions += arms.len().saturating_sub(1)
            }
            E::Escape { expr, arms } if checks::fallible(ctx, *expr) => {
                let Some(target) = ctx.callee(*expr) else {
                    continue;
                };
                for a in arms {
                    if a.guard.is_none()
                        && let PatKind::Ctor {
                            res: Res::Def(d), ..
                        } = ctx.hir.pats[a.pat].kind
                        && ctx.constant_fallback(ctx.stripped(a.body))
                    {
                        facts.defaults.push((
                            format!("{}:{}", symbol(ctx, target), symbol(ctx, d)),
                            ctx.place(ctx.expr_span(a.body)),
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    facts
}

fn changed_tests<'a>(old: &Snapshot, new: &'a Snapshot) -> HashSet<&'a str> {
    let mut pending = Vec::new();
    for (name, f) in &new.functions {
        if f.impact.tested
            && (f.test || !f.checks.is_empty())
            && old
                .functions
                .get(name)
                .is_none_or(|p| p.fingerprint != f.fingerprint)
        {
            pending.push(name.as_str());
        }
    }
    let mut changed = HashSet::new();
    while let Some(name) = pending.pop() {
        if changed.insert(name)
            && let Some(f) = new.functions.get(name)
        {
            pending.extend(f.impact.callees.iter().map(String::as_str));
        }
    }
    changed
}
pub(super) struct Comparison<'a> {
    changed: HashSet<&'a str>,
    current: &'a Snapshot,
}
impl<'a> Comparison<'a> {
    pub fn new(old: &Snapshot, new: &'a Snapshot) -> Self {
        Self {
            changed: changed_tests(old, new),
            current: new,
        }
    }
    pub fn check(&self, name: &str, prev: &Body, now: &Body, report: &mut Report) {
        let a = &prev.impact;
        let b = &now.impact;
        if a.uses_input && b.fixed {
            report.push(EL511, || {
                Finding::lint(EL511, now.at.clone()).related("baseline_logic", prev.at.clone())
            });
        }
        if !now.test && b.decisions > a.decisions && !self.changed.contains(name) {
            report.push(EL512, || {
                Finding::lint(EL512, now.at.clone())
                    .message(format!(
                        "Branches grew from {} to {} without a change in a test reaching this function.",
                        a.decisions, b.decisions
                    ))
                    .related("baseline_definition", prev.at.clone())
            });
        }
        if prev.test && now.test && !prev.checks.is_empty() && now.checks.len() >= prev.checks.len()
        {
            let direct: HashSet<_> = b.callees.iter().collect();
            let missing = a
                .callees
                .iter()
                .filter(|target| !direct.contains(target))
                .collect::<Vec<_>>();
            if !missing.is_empty() {
                let mut pending = b.callees.iter().collect::<Vec<_>>();
                let mut subjects = HashSet::new();
                while let Some(symbol) = pending.pop() {
                    if subjects.insert(symbol)
                        && let Some(body) = self.current.functions.get(symbol)
                    {
                        pending.extend(&body.impact.callees);
                    }
                }
                for target in missing {
                    if !subjects.contains(target)
                        && let Some(body) = self.current.functions.get(target)
                        && !body.test
                        && body.checks.is_empty()
                    {
                        report.push(EL508, || {
                            Finding::lint(EL508, now.at.clone())
                                .related("baseline_test", prev.at.clone())
                                .related("lost_subject", body.at.clone())
                        });
                        break;
                    }
                }
            }
        }
        if !a.guards.is_empty() {
            let mut here = HashMap::new();
            for (guard, _) in &b.guards {
                *here.entry(guard.clone()).or_insert(0usize) += 1;
            }
            for (callee, slots) in &b.forwarded {
                let Some(body) = self.current.functions.get(callee) else {
                    continue;
                };
                for (guard, _) in &body.impact.guards {
                    if let Some(&Some(slot)) = slots.get(guard.slot) {
                        let mapped = Guard {
                            slot,
                            condition: guard.condition.clone(),
                        };
                        *here.entry(mapped).or_default() += 1;
                    }
                }
            }
            for (guard, at) in &a.guards {
                if let Some(left) = here.get_mut(guard)
                    && *left > 0
                {
                    *left -= 1;
                    continue;
                }
                report.push(EL509, || {
                    Finding::lint(EL509, now.at.clone()).related("baseline_guard", at.clone())
                });
            }
        }
        let mut defaults = HashMap::new();
        for (k, _) in &a.defaults {
            *defaults.entry(k.as_str()).or_default() += 1;
        }
        for (k, at) in &b.defaults {
            if !super::consume(&mut defaults, k) {
                report.push(EL510, || {
                    Finding::lint(EL510, at.clone()).related("baseline_definition", prev.at.clone())
                });
            }
        }
    }
}

// Moved bodies were matched by the caller. Only new public entry points
// count here, so extracting existing code into a private helper is quiet.
pub(super) fn added(body: &Body, public: bool, report: &mut Report) {
    if public && !body.test && !body.impact.tested && body.impact.decisions > 0 {
        report.push(EL512, || {
            Finding::lint(EL512, body.at.clone())
                .message("No test reaches this new public function with branches.".into())
        });
    }
}
