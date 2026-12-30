//! Bounded normal-path analysis for scoped effects and owned handles.
//! Only match standard operations and cleanup functions of the acquired type.
use super::{
    Context, checks,
    data::Data,
    effects::{cleanup_for, operation},
    flow::{Index, statement},
    functions::Function,
};
use crate::{
    report::{Finding, Report},
    rule::Rule::*,
};
use emela_resolve::hir::{
    Block, DefKind, ExprId, ExprKind as E, Item, LocalId, PatKind, Res, Stmt,
};
use std::collections::{HashMap, HashSet};

pub(super) fn run(data: &Data<'_, '_>, fns: &[Function<'_>], report: &mut Report) {
    if !(report.any(EL641, EL649) || report.selected(EL636)) {
        return;
    }
    let ctx = data.ctx;
    let ix = data.ix;
    if report.any(EL643, EL644) {
        releases(ctx, ix, report);
    }
    let mut discards = HashSet::new();
    for (_, expr) in ctx.hir.exprs.iter() {
        if !ctx.trees.contains_key(&expr.span.module) {
            continue;
        }
        if let E::Block(b) = &expr.kind {
            if report.selected(EL642) || report.selected(EL649) {
                handles(ctx, ix, b, report);
            }
            for s in &b.stmts {
                if let Stmt::Let { pat, value, .. } = s
                    && let PatKind::Tuple(xs) = &ctx.hir.pats[*pat].kind
                    && let [_, state] = xs.as_slice()
                    && matches!(ctx.hir.pats[*state].kind, PatKind::Wild)
                {
                    discards.insert(*value);
                }
            }
        }
        if report.selected(EL646)
            && let E::With { body, .. } = expr.kind
        {
            let mut at = body;
            let mut depth = 1;
            while let E::With { body, .. } = ctx.kind(ctx.stripped(at)) {
                depth += 1;
                at = *body;
                if depth == 4 {
                    report.push(EL646, || {
                        Finding::lint(EL646, ctx.place(expr.span))
                            .related("nested_scope", ctx.place(ctx.expr_span(at)))
                    });
                    break;
                }
            }
        }
    }
    if report.selected(EL641) || report.selected(EL636) {
        for (id, e) in ctx.hir.exprs.iter() {
            if !ctx.trees.contains_key(&e.span.module) {
                continue;
            }
            if let E::With { body, handlers } = &e.kind {
                for h in handlers {
                    if let (Some(v), (Res::Def(d), _)) = (h.bind, h.supplier())
                        && ctx.builtin(d, &["Std", "State"], "State")
                    {
                        state(ctx, ix, *body, Some(v), true, report);
                    }
                }
            } else if ctx
                .callee(id)
                .is_some_and(|d| ctx.builtin(d, &["Std", "State"], "run"))
                && let Some(args) = ctx.args(id)
                && let [_, closure] = args.as_slice()
                && let E::Lambda { body, .. } = ctx.kind(*closure)
            {
                state(ctx, ix, *body, None, discards.contains(&id), report);
            }
        }
    }
    if !(report.selected(EL645) || report.selected(EL648)) {
        return;
    }
    for f in fns
        .iter()
        .filter(|f| f.ordinary && !f.synthetic && !ix.values.contains(&f.def))
    {
        let Some(declared) = &f.item.sig.uses else {
            continue;
        };
        let Some(actual) = ctx.types.effects.get(f.body) else {
            continue;
        };
        if declared.items.is_empty() || actual.elems().len() != actual.tags().count() {
            continue;
        }
        if ctx.hir.defs[f.def].is_pub
            && ctx.pure(f.body)
            && declared.items.iter().all(|e| {
                matches!(e.res, Res::Def(d)
                    if ctx.hir.defs[d].kind == DefKind::Effect && !ctx.hir.is_host_effect(d))
            })
        {
            report.push(EL648, || {
                Finding::lint(EL648, ctx.place(declared.span))
                    .related("body", ctx.place(ctx.expr_span(f.body)))
            });
        }
        if !report.selected(EL645) {
            continue;
        }
        for tag in actual.tags() {
            if ctx.hir.is_host_effect(tag.def)
                || !declared.items.iter().any(|x| x.res == Res::Def(tag.def))
            {
                continue;
            }
            let mut sources = ctx.walk(f.body, true).filter(|&e| {
                matches!(ctx.kind(e), E::Call { .. } | E::Use { .. })
                    && ctx
                        .types
                        .effects
                        .get(e)
                        .is_some_and(|row| row.tags().any(|x| x.def == tag.def))
            });
            if let Some(one) = sources.next()
                && sources.next().is_none()
                && let Some(target) = ctx.callee(one).and_then(|d| data.functions.get(&d))
                && ctx.pure(target.body)
                && !target.synthetic
                && target.ordinary
                && let Some(uses) = &target.item.sig.uses
                && uses.items.iter().any(|e| e.res == Res::Def(tag.def))
            {
                report.push(EL645, || {
                    Finding::lint(EL645, ctx.place(ctx.expr_span(one)))
                        .related("declared_effect", ctx.place(uses.span))
                        .related("caller", ctx.place(f.at))
                });
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Read,
    Write(ExprId),
}
fn state(
    ctx: &Context<'_>,
    ix: &Index,
    body: ExprId,
    v: Option<LocalId>,
    final_dropped: bool,
    report: &mut Report,
) {
    let E::Block(b) = ctx.kind(body) else { return };
    let op = |id, name| {
        let receiver = operation(ctx, id, "State", "State", name)?;
        match v {
            Some(x) => (ctx.local(receiver) == Some(x)).then_some(receiver),
            None => matches!(ctx.kind(receiver), E::Use { effect: Res::Def(d), .. }
                if ctx.builtin(*d, &["Std", "State"], "State"))
            .then_some(receiver),
        }
    };
    if let Some(v) = v
        && ix.uses_of(v).iter().any(|e| !ix.receivers.contains_key(e))
    {
        return;
    }
    let mut saved = HashMap::new();
    let mut pending = None;
    for (i, e) in b
        .stmts
        .iter()
        .filter_map(statement)
        .chain(b.tail)
        .enumerate()
    {
        let event = if op(e, "get").is_some() {
            Some(Event::Read)
        } else if op(e, "set").is_some() {
            if let E::Call { args, .. } = ctx.kind(e) {
                args.first().map(|a| Event::Write(a.value))
            } else {
                None
            }
        } else {
            None
        };
        match event {
            Some(Event::Read) => {
                saved.clear();
                saved.insert(e, i);
                pending = None;
            }
            Some(Event::Write(value)) => {
                if ctx.walk(value, true).any(|id| {
                    matches!(
                        ctx.kind(id),
                        E::Call { .. } | E::With { .. } | E::Use { .. }
                    )
                }) {
                    pending = None;
                    saved.clear();
                }
                if let Some(previous) = pending {
                    let restore = ix.origin(ctx, value).filter(|v| saved.contains_key(v));
                    if let Some(original) = restore {
                        report.push(EL636, || {
                            Finding::lint(EL636, ctx.place(ctx.expr_span(e)))
                                .related("saved", ctx.place(ctx.expr_span(original)))
                                .related("unobserved_write", ctx.place(ctx.expr_span(previous)))
                        });
                        pending = None;
                        saved.clear();
                        continue;
                    }
                    report.push(EL641, || {
                        Finding::lint(EL641, ctx.place(ctx.expr_span(previous)))
                            .related("overwritten_by", ctx.place(ctx.expr_span(e)))
                    });
                }
                pending = Some(e);
            }
            None => {
                if !matches!(ctx.kind(e), E::Unit | E::Lit(_) | E::Path(_)) {
                    pending = None;
                    saved.clear();
                }
            }
        }
    }
    if final_dropped && let Some(last) = pending {
        report.push(EL641, || {
            Finding::lint(EL641, ctx.place(ctx.expr_span(last)))
                .related("scope", ctx.place(ctx.expr_span(body)))
        });
    }
}

// Minimum and maximum counts on normal paths. A branch that cannot be
// represented precisely is not evidence for a skipped or duplicate release.
#[derive(Default, Clone, Copy)]
struct Counts(usize, usize);
fn counts(ctx: &Context<'_>, id: ExprId, hits: &HashSet<ExprId>) -> Option<Counts> {
    let sum = |a: Counts, b: Counts| Counts(a.0 + b.0, a.1 + b.1);
    let union = |a: Counts, b: Counts| Counts(a.0.min(b.0), a.1.max(b.1));
    if hits.contains(&id) {
        return Some(Counts(1, 1));
    }
    match ctx.kind(id) {
        E::If {
            cond,
            then_branch,
            else_branch,
        } => {
            let b = if let Some(e) = else_branch {
                counts(ctx, *e, hits)?
            } else {
                Counts::default()
            };
            let a = counts(ctx, *then_branch, hits)?;
            let paths = if ctx.refers_to(*cond, ctx.yes) {
                a
            } else if ctx.refers_to(*cond, ctx.no) {
                b
            } else {
                union(a, b)
            };
            Some(sum(counts(ctx, *cond, hits)?, paths))
        }
        E::Match { scrutinee, arms }
            if ctx.real_match(id) && arms.iter().all(|a| a.guard.is_none()) =>
        {
            let branches = arms
                .iter()
                .map(|a| counts(ctx, a.body, hits))
                .collect::<Option<Vec<_>>>()?;
            Some(sum(
                counts(ctx, *scrutinee, hits)?,
                branches.into_iter().reduce(union)?,
            ))
        }
        E::Fail(_) | E::Escape { .. } | E::Match { .. } => None,
        E::Binary {
            op: emela_resolve::hir::BinaryOp::And | emela_resolve::hir::BinaryOp::Or,
            ..
        } => None,
        _ if ctx.is_todo(id) || ctx.panic.is_some() && ctx.callee(id) == ctx.panic => None,
        _ => ctx
            .children_now(id)
            .into_iter()
            .try_fold(Counts::default(), |a, e| {
                Some(sum(a, counts(ctx, e, hits)?))
            }),
    }
}

fn handles(ctx: &Context<'_>, ix: &Index, b: &Block, report: &mut Report) {
    for (i, s) in b.stmts.iter().enumerate() {
        let Stmt::Let {
            pat, value: open, ..
        } = *s
        else {
            continue;
        };
        let PatKind::Bind(v) = ctx.hir.pats[pat].kind else {
            continue;
        };
        let rest = || b.stmts[i + 1..].iter().filter_map(statement).chain(b.tail);
        if report.selected(EL642)
            && ["Tasks", "TaskGroup"]
                .iter()
                .any(|name| operation(ctx, open, "Task", name, "start").is_some())
        {
            let mut hits = HashSet::new();
            let mut first = None;
            for e in rest().flat_map(|e| ctx.walk(e, false)) {
                if ctx
                    .callee(e)
                    .is_some_and(|d| ctx.builtin(d, &["Std", "Task"], "join"))
                    && ctx
                        .args(e)
                        .is_some_and(|a| a.iter().any(|&id| ctx.local(id) == Some(v)))
                {
                    first.get_or_insert(e);
                    hits.insert(e);
                }
            }
            if let Some(join) = first
                && ix.uses_of(v).len() == hits.len()
                && rest().all(|e| counts(ctx, e, &hits).is_some_and(|n| n.0 == 0))
            {
                report.push(EL642, || {
                    Finding::lint(EL642, ctx.place(ctx.expr_span(open)))
                        .related("conditional_join", ctx.place(ctx.expr_span(join)))
                });
            }
            continue;
        }
        if !report.selected(EL649) || ix.uses_of(v).len() != 1 {
            continue;
        }
        let Some(close) = cleanup_for(ctx, open) else {
            continue;
        };
        let mut interrupted = None;
        for e in rest() {
            if ctx.callee(e) == Some(close)
                && ctx
                    .args(e)
                    .is_some_and(|a| a.first().is_some_and(|&arg| ctx.local(arg) == Some(v)))
            {
                if let Some(failure) = interrupted {
                    report.push(EL649, || {
                        Finding::lint(EL649, ctx.place(ctx.expr_span(failure)))
                            .related("acquired_handle", ctx.place(ctx.expr_span(open)))
                            .related("later_cleanup", ctx.place(ctx.expr_span(e)))
                    });
                }
                break;
            }
            if checks::fallible(ctx, e) {
                interrupted.get_or_insert(e);
            }
        }
    }
}
fn releases(ctx: &Context<'_>, ix: &Index, report: &mut Report) {
    for (d, item) in ctx.hir.items.iter() {
        let Item::Handler(h) = item else { continue };
        let (Some(at), Some(init), Some(ctor), Some((this, release))) =
            (ctx.hir.defs[d].span, h.init, h.ctor, h.release)
        else {
            continue;
        };
        if !ctx.trees.contains_key(&at.module) {
            continue;
        }
        let E::Block(b) = ctx.kind(init) else {
            continue;
        };
        let Some(make) = b.tail.filter(|&e| ctx.callee(e) == Some(ctor)) else {
            continue;
        };
        for (arg, field) in ctx
            .args(make)
            .unwrap_or_default()
            .into_iter()
            .zip(&h.fields)
        {
            let Some(open) = ix.origin(ctx, arg) else {
                continue;
            };
            let Some(close) = cleanup_for(ctx, open) else {
                continue;
            };
            let is_field = |e| {
                matches!(ctx.kind(e), E::Field { base, name }
                    if ctx.local(*base) == Some(this) && name.name == field.name)
            };
            let references = ctx.walk(release, false).filter(|&e| is_field(e)).count();
            let calls: Vec<_> = ctx
                .walk(release, false)
                .filter(|&id| {
                    ctx.callee(id) == Some(close)
                        && ctx
                            .args(id)
                            .is_some_and(|args| matches!(args.as_slice(), [v] if is_field(*v)))
                })
                .collect();
            if calls.is_empty() || calls.len() != references {
                continue;
            }
            let hits = calls.iter().copied().collect();
            let Some(Counts(min, max)) = counts(ctx, release, &hits) else {
                continue;
            };
            if min == 0 && max > 0 {
                report.push(EL643, || {
                    Finding::lint(EL643, ctx.place(ctx.expr_span(calls[0])))
                        .related("acquired_field", ctx.place(field.span))
                        .related("release", ctx.place(ctx.expr_span(release)))
                });
            }
            if min >= 2 {
                report.push(EL644, || {
                    Finding::lint(EL644, ctx.place(ctx.expr_span(calls[1])))
                        .related("first_cleanup", ctx.place(ctx.expr_span(calls[0])))
                });
            }
        }
    }
}
