//! Test oracles, explicit stubs, and failures discarded by escape arms.
use std::collections::HashSet;

use emela_resolve::hir::{
    Arm, BinaryOp, ExprId, ExprKind, Item, Literal, PatKind, Res, Stmt, UnaryOp, int_literal_value,
};
use emela_syntax::SyntaxKind::HANDLER_RELEASE;
use emela_types::{Prim, Ty};

use super::Context;
use crate::report::{Finding, Report};
use crate::rule::Rule::*;

pub(super) fn run(ctx: &Context<'_>, report: &mut Report) {
    if ![EL001, EL002, EL003, EL004, EL006, EL101, EL102]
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
            ExprKind::Call { callee, args }
                if ctx.refers_to(*callee, ctx.panic) && args.len() == 1 =>
            {
                if let ExprKind::Lit(Literal::String(message)) = ctx.kind(args[0].value)
                    && matches!(
                        message.trim().to_ascii_lowercase().as_str(),
                        "todo" | "not implemented" | "not yet implemented" | "unimplemented"
                    )
                {
                    ctx.emit(report, EL102, expr.span);
                }
            }
            ExprKind::Assert(condition) => {
                if ctx.refers_to(*condition, ctx.yes) && !markers.contains(&id) {
                    ctx.emit(report, EL002, expr.span);
                } else if let ExprKind::Binary {
                    op: BinaryOp::Eq,
                    lhs,
                    rhs,
                } = ctx.kind(*condition)
                    && same_primitive(ctx, *lhs, *rhs)
                {
                    report.push(EL002, || {
                        Finding::lint(EL002, ctx.place(expr.span))
                            .message("Both sides of this equality are the same integer, string or Bool value.".into())
                            .related("same_value", ctx.place(ctx.expr_span(*rhs)))
                    });
                }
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

fn integer(ctx: &Context<'_>, id: ExprId) -> Option<i128> {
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
    if !ty.is_integer() && !matches!(ty, Prim::Bool | Prim::String) {
        return false;
    }
    match (ctx.kind(left), ctx.kind(right)) {
        (ExprKind::Path(Res::Local(a)), ExprKind::Path(Res::Local(b))) => a == b,
        (ExprKind::Path(Res::Def(a)), ExprKind::Path(Res::Def(b))) => {
            a == b && (Some(*a) == ctx.yes || Some(*a) == ctx.no)
        }
        _ if ty.is_integer() => integer(ctx, left).is_some_and(|a| Some(a) == integer(ctx, right)),
        (ExprKind::Lit(Literal::String(a)), ExprKind::Lit(Literal::String(b))) => a == b,
        _ => false,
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
        }
    }
    escapes
}

fn fallible(ctx: &Context<'_>, id: ExprId) -> bool {
    ctx.types.errors.get(id).is_some_and(|e| !e.is_empty())
}

/// An assertion can be bypassed by a failure *before* it or in its condition.
/// An error after the last assertion does not establish this. Avoid inferring
/// evaluation order through other control flow or a nested failure handler.
fn exposed_assertion(ctx: &Context<'_>, target: ExprId) -> Option<ExprId> {
    let mut work = vec![target];
    let mut may_fail = false;
    while let Some(id) = work.pop() {
        match ctx.kind(id) {
            ExprKind::Block(b) => {
                work.extend(b.tail);
                for s in b.stmts.iter().rev() {
                    if let Stmt::Let { value, .. } | Stmt::Expr(value) = s {
                        work.push(*value);
                    }
                }
            }
            ExprKind::Assert(_) if may_fail || fallible(ctx, id) => return Some(id),
            _ => may_fail |= fallible(ctx, id),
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
