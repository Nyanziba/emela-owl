//! Follow immutable values through bindings, record copies and short
//! call chains. Ordinary shadowing does not modify an Emela value.
use super::{
    Context, checks,
    data::{Data, discarded},
    flow::{Index, statement},
    functions::Function,
};
use crate::{
    report::{Finding, Report},
    rule::Rule::*,
};
use emela_resolve::hir::{Arm, BinaryOp as Op, Block, ExprId, ExprKind as E, PatKind, Res};
use emela_types::Ty;
use std::collections::HashMap;

pub(super) fn run(data: &mut Data<'_, '_>, fns: &[Function<'_>], report: &mut Report) {
    if !(report.any(EL631, EL635)
        || report.selected(EL624)
        || report.selected(EL626)
        || report.selected(EL647))
    {
        return;
    }
    let ctx = data.ctx;
    let ix = data.ix;
    let before = data.limited;
    for f in fns.iter().filter(|f| f.ordinary && !f.synthetic) {
        for id in ctx.walk(f.body, false) {
            match ctx.kind(id) {
                E::Block(b) => unused(data, b, report),
                E::Escape { expr, arms } if checks::fallible(ctx, *expr) => {
                    errors(data, *expr, arms, report)
                }
                E::Update { base, fields, .. } if report.selected(EL631) => {
                    if let Some(v) = ctx.local(*base)
                        && ix.uses_of(v) != [*base]
                    {
                        continue;
                    }
                    let Some(first) = ix.origin(ctx, *base) else {
                        continue;
                    };
                    let E::Update { fields: prev, .. } = ctx.kind(first) else {
                        continue;
                    };
                    for field in fields {
                        let Some(label) = &field.label else { continue };
                        if let Some(old) = prev
                            .iter()
                            .find(|arg| arg.label.as_ref().is_some_and(|v| v.name == label.name))
                        {
                            report.push(EL631, || {
                                Finding::lint(EL631, ctx.place(label.span)).related(
                                    "overwritten_value",
                                    ctx.place(ctx.expr_span(old.value)),
                                )
                            });
                        }
                    }
                }
                E::If {
                    cond,
                    then_branch,
                    else_branch,
                } if report.selected(EL633) => {
                    let E::Binary { lhs, op, rhs } = *ctx.kind(*cond) else {
                        continue;
                    };
                    let (key, other) = if checks::integer(ctx, rhs) == Some(0) {
                        (lhs, rhs)
                    } else {
                        (rhs, lhs)
                    };
                    if checks::integer(ctx, other) != Some(0) || !matches!(op, Op::Ne | Op::Eq) {
                        continue;
                    }
                    let Some(tested) = ctx.local(key) else {
                        continue;
                    };
                    let Some(safe) = (if op == Op::Ne {
                        Some(*then_branch)
                    } else {
                        *else_branch
                    }) else {
                        continue;
                    };
                    let E::Binary {
                        op: Op::Div | Op::Rem,
                        rhs: divisor,
                        ..
                    } = *ctx.kind(ctx.stripped(safe))
                    else {
                        continue;
                    };
                    if let Some(used) = ctx.local(divisor)
                        && used != tested
                        && ctx.primitive_eq(key)
                        && ctx.types.exprs.get(key) == ctx.types.exprs.get(divisor)
                        && ix.origin(ctx, key) != ix.origin(ctx, divisor)
                        && !ctx.walk(safe, false).any(|e| ctx.local(e) == Some(tested))
                    {
                        report.push(EL633, || {
                            Finding::lint(EL633, ctx.place(ctx.expr_span(divisor)))
                                .related("zero_check", ctx.place(ctx.expr_span(*cond)))
                        });
                    }
                }
                _ => {
                    if report.selected(EL635) {
                        conversions(ctx, ix, id, report)
                    }
                }
            }
        }
    }
    if data.limited > before && report.selected(EL632) {
        *report.skipped.entry(EL632).or_default() += data.limited - before;
    }
}

fn unused(data: &mut Data<'_, '_>, b: &Block, report: &mut Report) {
    let ctx = data.ctx;
    let ix = data.ix;
    for (i, s) in b.stmts.iter().enumerate() {
        let Some(e) = discarded(ctx, ix, s) else {
            continue;
        };
        let Some(ty) = ctx.types.exprs.get(e) else {
            continue;
        };
        if *ty == Ty::UNIT {
            continue;
        }
        let mut computation = matches!(
            ctx.kind(e),
            E::Binary {
                op: Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem,
                ..
            }
        );
        if let Some(d) = ctx.callee(e) {
            if ctx.is_todo(e) || Some(d) == ctx.panic {
                continue;
            }
            let Some(args) = ctx.args(e) else { continue };
            let standard = [
                (&["String"][..], "trim"),
                (&["List"], "reverse"),
                (&["List"], "sort"),
                (&["Std", "Array"], "reverse"),
                (&["Std", "Array"], "sort"),
                (&["Std", "Array"], "set"),
            ]
            .iter()
            .any(|(module, name)| ctx.builtin(d, module, name));
            if let Some(&arg) = args.first()
                && let Some(v) = ctx.local(arg)
                && ctx.types.exprs.get(arg) == Some(ty)
                && let Some(origin) = ix.origin(ctx, arg)
            {
                let next = b
                    .stmts
                    .get(i + 1)
                    .and_then(statement)
                    .or_else(|| (i + 1 == b.stmts.len()).then_some(b.tail).flatten());
                let returns = b.tail.is_some_and(|result| ctx.local(result) == Some(v));
                let transformed = standard
                    || data.functions.get(&d).is_some_and(|f| {
                        f.ordinary && !matches!(ctx.kind(ctx.stripped(f.body)), E::Path(_))
                    });
                if transformed
                    && args.len() == 1
                    && let Some(use_at) = next
                    && ctx.callee(use_at).is_some()
                    && ctx
                        .args(use_at)
                        .is_some_and(|a| a.iter().any(|&e| ctx.local(e) == Some(v)))
                    && (checks::fallible(ctx, e)
                        || standard
                        || ctx.hir.defs[d].name.as_str().starts_with("validate"))
                {
                    report.push(EL633, || {
                        Finding::lint(EL633, ctx.place(ctx.expr_span(use_at)))
                            .related("discarded_value", ctx.place(ctx.expr_span(e)))
                            .related("input", ctx.place(ctx.expr_span(origin)))
                    });
                    continue;
                }
                if transformed && ctx.pure(e) && (standard || returns) {
                    report.push(EL624, || {
                        Finding::lint(EL624, ctx.place(ctx.expr_span(e)))
                            .related("original_input", ctx.place(ctx.hir.locals[v].span))
                    });
                    continue;
                }
            }
            if report.selected(EL632) && ctx.pure(e) {
                computation = data
                    .summarize(d)
                    .is_some_and(|s| !s.checks && s.result != 0);
            }
        }
        if computation && ctx.pure(e) {
            report.push(EL632, || Finding::lint(EL632, ctx.place(ctx.expr_span(e))));
        }
    }
}

fn conversions(ctx: &Context<'_>, ix: &Index, id: ExprId, report: &mut Report) {
    let Some(d) = ctx.callee(id) else { return };
    let Some(args) = ctx.args(id) else { return };
    let [inner] = args.as_slice() else { return };
    let Some(inner) = ix.origin(ctx, *inner) else {
        return;
    };
    let Some(first) = ctx.callee(inner) else {
        return;
    };
    let inverse = (ctx.builtin(d, &["Int64"], "to_int")
        && ctx.builtin(first, &["Int64"], "from_int"))
        || [&["List"][..], &["Std", "Array"]]
            .into_iter()
            .any(|m| ctx.builtin(d, m, "reverse") && ctx.builtin(first, m, "reverse"));
    if inverse
        && let Some(a) = ctx.args(inner)
        && let [input] = a.as_slice()
        && ctx.types.exprs.get(*input) == ctx.types.exprs.get(id)
    {
        report.push(EL635, || {
            Finding::lint(EL635, ctx.place(ctx.expr_span(id)))
                .related("original_value", ctx.place(ctx.expr_span(*input)))
        });
    }
}

fn errors(data: &Data<'_, '_>, subject: ExprId, arms: &[Arm], report: &mut Report) {
    let ctx = data.ctx;
    let value = |id| ctx.stripped(id);
    if report.selected(EL626)
        && let Some(call) = ctx.callee(subject).and_then(|d| data.functions.get(&d))
        && let E::Block(body) = ctx.kind(call.body)
        && let Some(success) = body.tail
        && ctx.refers_to(success, ctx.yes)
        && let Some(arm) = arms
            .iter()
            .find(|a| a.guard.is_none() && ctx.refers_to(value(a.body), ctx.yes))
        && !(matches!(ctx.hir.pats[arm.pat].kind, PatKind::Wild)
            && ctx
                .types
                .errors
                .get(subject)
                .is_some_and(|r| r.tags().count() > 1))
    {
        report.push(EL626, || {
            Finding::lint(EL626, ctx.place(ctx.expr_span(arm.body)))
                .related("success_value", ctx.place(ctx.expr_span(success)))
        });
        return;
    }
    let mut failures = HashMap::new();
    let mut defaults = HashMap::new();
    for arm in arms.iter().filter(|a| a.guard.is_none()) {
        let PatKind::Ctor {
            res: Res::Def(source),
            ..
        } = ctx.hir.pats[arm.pat].kind
        else {
            continue;
        };
        let e = value(arm.body);
        let duplicate = if let E::Fail(error) = *ctx.kind(e)
            && let Some(target) = ctx.resolved(error)
        {
            failures.insert(target, (source, arm)).map(|v| (EL634, v))
        } else if let Some(v) = ctx.value(e) {
            defaults.insert(v, (source, arm)).map(|v| (EL647, v))
        } else {
            None
        };
        if let Some((rule, (other, prev))) = duplicate
            && other != source
        {
            report.push(rule, || {
                Finding::lint(rule, ctx.place(ctx.hir.pats[arm.pat].span))
                    .related("other_error", ctx.place(ctx.hir.pats[prev.pat].span))
                    .related("same_result", ctx.place(ctx.expr_span(e)))
            });
        }
    }
}
