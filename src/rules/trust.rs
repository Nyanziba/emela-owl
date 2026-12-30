//! Test oracles and value use. Never assume an unknown callback was run.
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
use emela_resolve::hir::{BinaryOp, ExprId, ExprKind as E, LocalId, Res};
use emela_types::Ty;
use std::collections::HashMap;

pub(super) fn run(data: &mut Data<'_, '_>, fns: &[Function<'_>], report: &mut Report) {
    if !report.any(EL601, EL606) {
        return;
    }
    let ctx = data.ctx;
    let ix = data.ix;
    let mut observed = std::collections::HashSet::new();
    if report.selected(EL604) {
        for f in fns.iter().filter(|f| ctx.tests.contains(&f.def)) {
            for id in ctx.walk(f.body, false) {
                if let E::Assert(c) = *ctx.kind(id)
                    && let E::Binary {
                        op: BinaryOp::Eq,
                        lhs,
                        rhs,
                    } = *ctx.kind(c)
                {
                    for (call, expected) in [(lhs, rhs), (rhs, lhs)] {
                        if let Some(d) = ix.origin(ctx, call).and_then(|e| ctx.callee(e))
                            && let Some(v) = ix.origin(ctx, expected).and_then(|e| ctx.value(e))
                        {
                            observed.insert((d, v));
                        }
                    }
                }
            }
        }
    }
    let before = data.limited;
    for f in fns.iter().filter(|f| ctx.tests.contains(&f.def)) {
        for id in ctx.walk(f.body, false) {
            match ctx.kind(id) {
                E::Block(b) => {
                    let first = b
                        .stmts
                        .iter()
                        .filter_map(statement)
                        .chain(b.tail)
                        .find(|&e| matches!(ctx.kind(e), E::Assert(_)));
                    if let Some(at) = first
                        && report.selected(EL601)
                    {
                        for e in b
                            .stmts
                            .iter()
                            .filter_map(|s| discarded(ctx, ix, s))
                            .flat_map(|e| discarded_calls(ctx, ix, e))
                        {
                            if let Some(subject) = subject(data, e)
                                && data.summarize(subject.def).is_some_and(|s| !s.checks)
                            {
                                report.push(EL601, || {
                                    Finding::lint(EL601, ctx.place(ctx.expr_span(e))).related(
                                        "independent_assertion",
                                        ctx.place(ctx.expr_span(at)),
                                    )
                                });
                            }
                        }
                    }
                    let mut last = None;
                    for e in b.stmts.iter().filter_map(statement).chain(b.tail) {
                        let E::Assert(c) = *ctx.kind(e) else {
                            last = None;
                            continue;
                        };
                        if let Some((prev, cond)) = last
                            && same_check(ctx, c, cond, 64)
                        {
                            report.push(EL605, || {
                                Finding::lint(EL605, ctx.place(ctx.expr_span(e)))
                                    .related("previous_check", ctx.place(ctx.expr_span(prev)))
                            });
                        }
                        last = Some((e, c));
                    }
                }
                E::Assert(c) => {
                    if let E::Binary {
                        op: BinaryOp::Eq,
                        lhs,
                        rhs,
                    } = *ctx.kind(*c)
                        && let (Some(a), Some(b)) = (ix.origin(ctx, lhs), ix.origin(ctx, rhs))
                    {
                        for (actual, expected) in [(a, b), (b, a)] {
                            if let E::Escape { expr, arms } = ctx.kind(actual)
                                && checks::fallible(ctx, *expr)
                                && let Some(value) = ctx.value(expected)
                                && let Some(def) = ctx.callee(*expr)
                                && (observed.contains(&(def, value.clone()))
                                    || data.functions.get(&def).is_some_and(|f| {
                                        super::logic::possible_result(ctx, ix, f, &value)
                                    }))
                                && let Some(arm) = arms.iter().find(|arm| {
                                    arm.guard.is_none()
                                        && ctx.value(ctx.stripped(arm.body)).as_ref()
                                            == Some(&value)
                                })
                            {
                                report.push(EL604, || {
                                    Finding::lint(EL604, ctx.place(ctx.expr_span(expected)))
                                        .related(
                                            "failure_value",
                                            ctx.place(ctx.expr_span(arm.body)),
                                        )
                                        .related(
                                            "fallible_operation",
                                            ctx.place(ctx.expr_span(*expr)),
                                        )
                                });
                            }
                            if report.selected(EL602)
                                && let Some(subject) = subject(data, actual)
                                && let Some(body) = ctx.sole_expr(subject.body)
                                && let Some(args) = ctx.args(actual)
                            {
                                let params: HashMap<_, _> = subject
                                    .item
                                    .sig
                                    .params
                                    .iter()
                                    .map(|p| p.local)
                                    .zip(args)
                                    .collect();
                                let mut ops = 0;
                                if same_formula(ctx, ix, body, expected, &params, &mut ops, &mut 96)
                                    && ops >= 2
                                    && ctx.walk(body, false).any(|e| {
                                        ctx.local(e).is_some_and(|v| params.contains_key(&v))
                                    })
                                {
                                    report.push(EL602, || {
                                        Finding::lint(EL602, ctx.place(ctx.expr_span(expected)))
                                            .related(
                                                "implementation",
                                                ctx.place(ctx.expr_span(body)),
                                            )
                                            .related("test_call", ctx.place(ctx.expr_span(actual)))
                                    });
                                }
                            }
                        }
                    }
                }
                _ => {
                    if !report.selected(EL606) {
                        continue;
                    }
                    let Some(helper) = ctx.callee(id) else {
                        continue;
                    };
                    let Some(args) = ctx.args(id) else { continue };
                    if args.is_empty() || ctx.types.exprs.get(id) != Some(&Ty::UNIT) {
                        continue;
                    }
                    let Some(s) = data.summarize(helper) else {
                        continue;
                    };
                    if !s.checks {
                        continue;
                    }
                    for (i, e) in args.iter().enumerate() {
                        if s.verified & (1 << i) == 0
                            && let Some(origin) = ix.origin(ctx, *e)
                            && subject(data, origin).is_some()
                            && let Some(f) = data.functions.get(&helper)
                        {
                            report.push(EL606, || {
                                Finding::lint(EL606, ctx.place(ctx.expr_span(*e)))
                                    .related("helper", ctx.place(f.at))
                                    .related("result", ctx.place(ctx.expr_span(origin)))
                            });
                        }
                    }
                }
            }
        }
    }
    if data.limited > before && report.selected(EL606) {
        *report.skipped.entry(EL606).or_default() += data.limited - before;
    }
}

/// Follow a discarded expression back to its calls. A second use of a
/// binding could verify the value. Don't cross it, a short circuit, or
/// an operation that could itself check the result (e.g. division).
fn discarded_calls(ctx: &Context<'_>, ix: &Index, root: ExprId) -> Vec<ExprId> {
    let mut calls = Vec::new();
    let mut pending = vec![root];
    while let Some(e) = pending.pop() {
        if ctx.callee(e).is_some() {
            calls.push(e);
            continue;
        }
        match ctx.kind(e) {
            E::Path(Res::Local(v)) if ix.uses_of(*v) == [e] => {
                pending.extend(ix.bindings.get(v).copied());
            }
            E::Binary {
                op: BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul,
                lhs,
                rhs,
            } if ctx.primitive_eq(e) && ctx.pure(e) => {
                pending.extend([*rhs, *lhs]);
            }
            E::Unary { operand, .. } if ctx.primitive_eq(e) && ctx.pure(e) => {
                pending.push(*operand);
            }
            E::Tuple(items) if ctx.pure(e) => pending.extend(items.iter().copied()),
            _ => {}
        }
    }
    calls
}

fn subject<'a, 's>(data: &Data<'a, 's>, call: ExprId) -> Option<&'a Function<'s>> {
    let ctx = data.ctx;
    let f = *data.functions.get(&ctx.callee(call)?)?;
    (f.ordinary && ctx.pure(call) && ctx.types.exprs.get(call)? != &Ty::UNIT).then_some(f)
}

fn same_check(ctx: &Context<'_>, a: ExprId, b: ExprId, depth: u8) -> bool {
    if depth == 0 || !ctx.primitive_eq(a) || ctx.types.exprs.get(a) != ctx.types.exprs.get(b) {
        return false;
    }
    match (ctx.kind(a), ctx.kind(b)) {
        (E::Path(Res::Local(x)), E::Path(Res::Local(y))) => x == y,
        (
            E::Binary { op, lhs, rhs },
            E::Binary {
                op: other,
                lhs: l,
                rhs: r,
            },
        ) => {
            op == other
                && same_check(ctx, *lhs, *l, depth - 1)
                && same_check(ctx, *rhs, *r, depth - 1)
        }
        (
            E::Unary { op, operand },
            E::Unary {
                op: other,
                operand: x,
            },
        ) => op == other && same_check(ctx, *operand, *x, depth - 1),
        _ => ctx.value(a).is_some_and(|v| ctx.value(b) == Some(v)),
    }
}

fn same_formula(
    ctx: &Context<'_>,
    ix: &Index,
    a: ExprId,
    b: ExprId,
    params: &HashMap<LocalId, ExprId>,
    ops: &mut usize,
    left: &mut usize,
) -> bool {
    if *left == 0 {
        return false;
    }
    *left -= 1;
    let a = ctx
        .local(a)
        .and_then(|v| params.get(&v))
        .copied()
        .unwrap_or(a);
    let (Some(a), Some(b)) = (ix.origin(ctx, a), ix.origin(ctx, b)) else {
        return false;
    };
    if !ctx.primitive_eq(a) || ctx.types.exprs.get(a) != ctx.types.exprs.get(b) {
        return false;
    }
    match (ctx.kind(a), ctx.kind(b)) {
        (
            E::Binary { op, lhs, rhs },
            E::Binary {
                op: other,
                lhs: l,
                rhs: r,
            },
        ) if op == other => {
            *ops += 1;
            same_formula(ctx, ix, *lhs, *l, params, ops, left)
                && same_formula(ctx, ix, *rhs, *r, params, ops, left)
        }
        (
            E::Unary { op, operand },
            E::Unary {
                op: other,
                operand: x,
            },
        ) if op == other => {
            *ops += 1;
            same_formula(ctx, ix, *operand, *x, params, ops, left)
        }
        (E::Path(Res::Local(x)), E::Path(Res::Local(y))) => x == y,
        _ => ctx.value(a).is_some_and(|v| ctx.value(b) == Some(v)),
    }
}
