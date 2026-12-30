//! Test oracles, explicit stubs, and failures discarded by escape arms.
use std::collections::HashSet;

use emela_resolve::hir::{
    Arm, BinaryOp, DefKind, ExprId, ExprKind, Item, Literal, PatKind, Res, Stmt, UnaryOp,
    int_literal_value,
};
use emela_syntax::SyntaxKind::HANDLER_RELEASE;
use emela_types::{Prim, Ty};

use super::Context;
use crate::report::{Finding, Report};
use crate::rule::Rule::*;

pub(super) fn run(ctx: &Context<'_>, report: &mut Report) {
    if ![
        EL001, EL002, EL003, EL004, EL006, EL101, EL102, EL105, EL106,
    ]
    .into_iter()
    .any(|r| report.selected(r))
    {
        return;
    }
    let test_escapes = tests(ctx, report);
    let mut markers = HashSet::new();
    // A single assert True can mark an intentionally successful match arm.
    if report.selected(EL002) {
        for (_, e) in ctx.hir.exprs.iter() {
            if !ctx.trees.contains_key(&e.span.module) {
                continue;
            }
            if let ExprKind::Match { arms, .. } | ExprKind::Escape { arms, .. } = &e.kind {
                for arm in arms {
                    markers.insert(ctx.sole_expr(arm.body).unwrap_or(arm.body));
                }
            }
        }
    }
    for (id, expr) in ctx.hir.exprs.iter() {
        if !ctx.trees.contains_key(&expr.span.module) {
            continue;
        }
        match &expr.kind {
            ExprKind::Call { .. } if ctx.is_todo(id) => ctx.emit(report, EL001, expr.span),
            ExprKind::Call { .. }
            | ExprKind::Binary {
                op: BinaryOp::Pipe, ..
            } if report.selected(EL102) && placeholder_panic(ctx, id) => {
                ctx.emit(report, EL102, expr.span);
            }
            ExprKind::Assert(condition) if report.selected(EL002) => {
                let trivial = ctx.refers_to(*condition, ctx.yes)
                    || matches!(ctx.kind(*condition), ExprKind::Unary { op: UnaryOp::Not, operand }
                        if ctx.refers_to(*operand, ctx.no));
                if trivial && !markers.contains(&id) {
                    ctx.emit(report, EL002, expr.span);
                } else if let ExprKind::Binary { op, lhs, rhs } = ctx.kind(*condition)
                    && (matches!(op, BinaryOp::Eq)
                        || (matches!(op, BinaryOp::Le | BinaryOp::Ge)
                            && matches!(ctx.types.exprs.get(*lhs), Some(Ty::Prim(p)) if p.is_integer())))
                    && same_primitive(ctx, *lhs, *rhs)
                {
                    report.push(EL002, || {
                        Finding::lint(EL002, ctx.place(expr.span))
                            .message("Comparing this value to itself always succeeds for this type and operator.".into())
                            .related("same_value", ctx.place(ctx.expr_span(*rhs)))
                    });
                }
            }
            ExprKind::Match { arms, .. } if report.selected(EL106) => {
                identical_results(ctx, report, id, arms);
            }
            ExprKind::Escape { expr: target, arms }
                if report.selected(EL006) || report.selected(EL101) =>
            {
                escape(ctx, report, id, *target, arms, test_escapes.contains(&id));
            }
            _ => {}
        }
    }
}

// A pipe stores its effective argument on the binary expression, not the
// syntactic call on the right. Limit this check to a single literal argument.
fn placeholder_panic(ctx: &Context<'_>, id: ExprId) -> bool {
    let (callee, message) = match ctx.kind(id) {
        ExprKind::Call { callee, args } if args.len() == 1 => (*callee, args[0].value),
        ExprKind::Binary {
            op: BinaryOp::Pipe,
            lhs,
            rhs,
        } => {
            let callee = match ctx.kind(*rhs) {
                ExprKind::Call { callee, args } if args.is_empty() => *callee,
                _ => *rhs,
            };
            (callee, *lhs)
        }
        _ => return false,
    };
    ctx.refers_to(callee, ctx.panic)
        && matches!(ctx.kind(message), ExprKind::Lit(Literal::String(text)) if matches!(
            text.trim().to_ascii_lowercase().as_str(),
            "todo" | "not implemented" | "not yet implemented" | "unimplemented"
        ))
}

pub(super) fn integer(ctx: &Context<'_>, id: ExprId) -> Option<i128> {
    match ctx.kind(id) {
        ExprKind::Lit(Literal::Int(text)) => int_literal_value(text),
        ExprKind::Unary {
            op: UnaryOp::Neg,
            operand,
        } => match ctx.kind(*operand) {
            ExprKind::Lit(Literal::Int(text)) => int_literal_value(text)?.checked_neg(),
            _ => None,
        },
        _ => None,
    }
}

fn same_primitive(ctx: &Context<'_>, left: ExprId, right: ExprId) -> bool {
    let Some(Ty::Prim(ty)) = ctx.types.exprs.get(left) else {
        return false;
    };
    if ctx.types.exprs.get(left) != ctx.types.exprs.get(right) {
        return false;
    }
    if !ty.is_integer() && !matches!(ty, Prim::Bool | Prim::String) {
        return false;
    }
    match (ctx.kind(left), ctx.kind(right)) {
        (ExprKind::Path(Res::Local(a)), ExprKind::Path(Res::Local(b))) => a == b,
        (ExprKind::Path(Res::Def(a)), ExprKind::Path(Res::Def(b))) => {
            a == b
                && (Some(*a) == ctx.yes
                    || Some(*a) == ctx.no
                    || ctx.hir.defs[*a].kind == DefKind::Const)
        }
        _ if ty.is_integer() => integer(ctx, left).is_some_and(|a| Some(a) == integer(ctx, right)),
        (ExprKind::Lit(Literal::String(a)), ExprKind::Lit(Literal::String(b))) => a == b,
        _ => false,
    }
}

// A repeated spelling in different patterns can name different locals. Compare
// resolved IDs and built-in values, excluding guards and computed expressions.
fn identical_results(ctx: &Context<'_>, report: &mut Report, id: ExprId, arms: &[Arm]) {
    if arms.len() < 2 || arms.iter().any(|arm| arm.guard.is_some()) {
        return;
    }
    let span = ctx.expr_span(id);
    let node = ctx.trees[&span.module].covering_element(span.range);
    if node.kind() != emela_syntax::SyntaxKind::MATCH_EXPR {
        return;
    }
    let result = |arm: &Arm| ctx.sole_expr(arm.body).unwrap_or(arm.body);
    let first = result(&arms[0]);
    if arms[1..]
        .iter()
        .all(|arm| same_primitive(ctx, first, result(arm)))
    {
        report.push(EL106, || {
            Finding::lint(EL106, ctx.place(span))
                .related("first_result", ctx.place(ctx.expr_span(first)))
                .related("same_result", ctx.place(ctx.expr_span(result(&arms[1]))))
        });
    }
}

fn unit(ctx: &Context<'_>, mut id: ExprId) -> bool {
    loop {
        match ctx.kind(id) {
            ExprKind::Unit => return true,
            ExprKind::Block(b) if b.stmts.is_empty() => {
                let Some(tail) = b.tail else { return true };
                id = tail;
            }
            _ => return false,
        }
    }
}

/// Traverse the test's own expressions. Declaring a closure or a local fn does
/// not execute it and cannot establish that the test checks the result.
fn tests(ctx: &Context<'_>, report: &mut Report) -> HashSet<ExprId> {
    let mut escapes = HashSet::new();
    for &def in &ctx.tests {
        let Some(Item::Fn(f)) = ctx.hir.item(def) else {
            continue;
        };
        let Some(body) = f.body else { continue };
        if !ctx.trees.contains_key(&ctx.expr_span(body).module) {
            continue;
        }
        if unit(ctx, body) {
            ctx.emit(report, EL003, ctx.expr_span(body));
            continue;
        }
        let mut work = vec![body];
        let mut asserted = false;
        while let Some(id) = work.pop() {
            match ctx.kind(id) {
                ExprKind::Lambda { .. } => continue,
                ExprKind::Block(b) => {
                    for s in &b.stmts {
                        if let Stmt::Let { value, .. } | Stmt::Expr(value) = s {
                            work.push(*value);
                        }
                    }
                    work.extend(b.tail);
                    continue;
                }
                ExprKind::Assert(_) => asserted = true,
                ExprKind::Escape { .. } => {
                    escapes.insert(id);
                }
                _ => {}
            }
            work.extend(ctx.hir.child_exprs(id));
        }
        if !asserted
            && let Some(sig) = ctx.types.sigs.get(def)
            && let Ty::Fn(ty) = &sig.scheme.ty
            && ty.ret == Ty::BOOL
        {
            let at = match ctx.kind(body) {
                ExprKind::Block(b) => b.tail.unwrap_or(body),
                _ => body,
            };
            ctx.emit(report, EL004, ctx.expr_span(at));
        } else if !asserted && report.selected(EL105) && inert_test(ctx, body) {
            report.push(EL105, || {
                let finding = Finding::lint(EL105, ctx.place(ctx.expr_span(body)));
                if let Some(value) = ctx.sole_expr(body)
                    && matches!(ctx.types.exprs.get(value), Some(Ty::Fn(_)))
                {
                    finding
                        .message(
                            "This test returns a function. The test runner never calls it.".into(),
                        )
                        .related("uninvoked_function", ctx.place(ctx.expr_span(value)))
                } else {
                    finding
                }
            });
        }
    }
    escapes
}

// This is a whitelist of values that require no user code to evaluate. A
// call (even one returning a function), interpolation, control flow, or an
// operation outside this list can perform the entire test on its own.
fn inert_test(ctx: &Context<'_>, body: ExprId) -> bool {
    let mut pending = vec![body];
    while let Some(id) = pending.pop() {
        match ctx.kind(id) {
            ExprKind::Unit | ExprKind::Lit(_) | ExprKind::Lambda { .. } => {}
            ExprKind::Path(Res::Local(_)) => {}
            ExprKind::Path(Res::Def(def))
                if matches!(
                    ctx.hir.defs[*def].kind,
                    DefKind::Fn | DefKind::Const | DefKind::Ctor
                ) => {}
            ExprKind::Block(block) => {
                for stmt in &block.stmts {
                    match stmt {
                        Stmt::Expr(value) | Stmt::Let { value, .. } => pending.push(*value),
                        Stmt::LocalFn(_) => {}
                    }
                }
                pending.extend(block.tail);
            }
            ExprKind::Tuple(_) | ExprKind::List { .. } => pending.extend(ctx.hir.child_exprs(id)),
            _ => return false,
        }
    }
    true
}

pub(super) fn fallible(ctx: &Context<'_>, id: ExprId) -> bool {
    ctx.types.errors.get(id).is_some_and(|e| !e.is_empty())
}

/// Track preceding failures within each straight-line sequence. Analyze
/// branches separately: a failure on the left cannot skip a check on the right.
/// Only the assertion's ordinary operand failures can be handled by escape.
fn exposed_assertion(ctx: &Context<'_>, target: ExprId) -> Option<ExprId> {
    let mut pending = vec![(target, false)];
    while let Some((id, mut may_fail)) = pending.pop() {
        match ctx.kind(id) {
            ExprKind::Block(b) => {
                let start = pending.len();
                for s in &b.stmts {
                    if let Stmt::Let { value, .. } | Stmt::Expr(value) = s {
                        pending.push((*value, may_fail));
                        may_fail |= fallible(ctx, *value);
                    }
                }
                if let Some(tail) = b.tail {
                    pending.push((tail, may_fail));
                }
                pending[start..].reverse();
            }
            ExprKind::If {
                cond,
                then_branch,
                else_branch,
            } => {
                may_fail |= fallible(ctx, *cond);
                if let Some(other) = else_branch {
                    pending.push((*other, may_fail));
                }
                pending.push((*then_branch, may_fail));
            }
            ExprKind::Match { scrutinee, arms } => {
                may_fail |= fallible(ctx, *scrutinee);
                for arm in arms.iter().rev() {
                    let guard_fails = arm.guard.is_some_and(|guard| fallible(ctx, guard));
                    pending.push((arm.body, may_fail || guard_fails));
                }
            }
            ExprKind::Assert(_) if may_fail || fallible(ctx, id) => return Some(id),
            _ => {}
        }
    }
    None
}

fn escape(
    ctx: &Context<'_>,
    report: &mut Report,
    id: ExprId,
    target: ExprId,
    arms: &[Arm],
    in_test: bool,
) {
    if !fallible(ctx, target) {
        return;
    }
    let Some(arm) = arms.iter().find(|arm| {
        matches!(ctx.hir.pats[arm.pat].kind, PatKind::Wild)
            && arm.guard.is_none()
            && unit(ctx, arm.body)
    }) else {
        return;
    };
    let span = ctx.expr_span(id);
    let element = ctx.trees[&span.module].covering_element(span.range);
    if element.ancestors().any(|n| n.kind() == HANDLER_RELEASE) {
        return;
    }
    let mut at = ctx.hir.pats[arm.pat].span;
    at.range = at.range.cover(ctx.expr_span(arm.body).range);
    if in_test
        && report.selected(EL006)
        && arms.len() == 1
        && let Some(assertion) = exposed_assertion(ctx, target)
    {
        report.push(EL006, || {
            Finding::lint(EL006, ctx.place(at))
                .related("assertion", ctx.place(ctx.expr_span(assertion)))
        });
    } else {
        report.push(EL101, || {
            Finding::lint(EL101, ctx.place(at))
                .related("fallible_expression", ctx.place(ctx.expr_span(target)))
        });
    }
}
