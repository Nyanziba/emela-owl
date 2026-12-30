//! Evidence for a changed test. Only compare a concrete expectation to
//! another expectation of a call whose resolved target and inputs agree.
use super::{Context, interface::symbol};
use crate::rules::branches::syntax_key;
use crate::{
    report::Place,
    rules::flow::{Index, Value},
};
use emela_resolve::hir::{BinaryOp, ExprId, ExprKind, Literal, PatKind, Res};
use emela_syntax::SyntaxKind;

fn written(ctx: &Context<'_>, id: ExprId) -> String {
    let span = ctx.expr_span(id);
    let elem = ctx.trees[&span.module].covering_element(span.range);
    if let Some(n) = elem.as_node() {
        syntax_key(n)
    } else {
        elem.to_string()
    }
}

// A budget for the entire expansion prevents exponential work on repeated
// aliases. Only identities independent of run-local IDs can leave the snapshot.
fn value_key(ctx: &Context<'_>, ix: &Index, id: ExprId, left: &mut usize) -> Option<String> {
    *left = left.checked_sub(1)?;
    let id = ix.origin(ctx, id)?;
    if let Some(v) = ctx.value(id) {
        return Some(format!("{v:?}"));
    }
    let mut items = |v: &[ExprId]| -> Option<Vec<String>> {
        v.iter().map(|&n| value_key(ctx, ix, n, left)).collect()
    };
    if let Some(f) = ctx.callee(id) {
        let args = items(&ctx.args(id)?)?;
        return Some(format!("{}({})", symbol(ctx, f), args.join(",")));
    }
    Some(match ctx.kind(id) {
        ExprKind::Path(Res::Def(d)) => symbol(ctx, *d),
        ExprKind::Unit => "()".into(),
        ExprKind::Tuple(ts) => format!("({})", items(ts)?.join(",")),
        ExprKind::List { elems, rest: None } => format!("[{}]", items(elems)?.join(",")),
        ExprKind::Lit(Literal::Float(t)) => format!("float{t}"),
        ExprKind::Binary { op, lhs, rhs } => format!("{op:?}({})", items(&[*lhs, *rhs])?.join(",")),
        ExprKind::Unary { op, operand } => format!("{op:?}({})", items(&[*operand])?.join(",")),
        _ => return None,
    })
}

#[derive(PartialEq, Eq, Debug, Hash)]
pub(super) enum Expectation {
    Equal(Value),
    Float(u64),
    SomeValue(String),
    Range(BinaryOp, i128),
    Present,
}

impl Expectation {
    pub fn literal(&self) -> bool {
        matches!(self, Self::Equal(_) | Self::Float(_))
    }

    pub fn weaker_than(&self, old: &Self) -> bool {
        match (old, self) {
            (Self::Equal(Value::Integer(a)), Self::Range(op, b)) => match op {
                BinaryOp::Lt => a < b,
                BinaryOp::Le => a <= b,
                BinaryOp::Gt => a > b,
                BinaryOp::Ge => a >= b,
                _ => false,
            },
            (Self::SomeValue(_), Self::Present) => true,
            (Self::Range(first, a), Self::Range(second, b)) => {
                // Integer intervals have equivalent strict and inclusive
                // forms (x > 3 and x >= 4). Compare their closed endpoints.
                let endpoint = |op: &BinaryOp, n: &i128| match op {
                    BinaryOp::Gt => Some((true, n.checked_add(1)?)),
                    BinaryOp::Ge => Some((true, *n)),
                    BinaryOp::Lt => Some((false, n.checked_sub(1)?)),
                    BinaryOp::Le => Some((false, *n)),
                    _ => None,
                };
                match (endpoint(first, a), endpoint(second, b)) {
                    (Some((true, x)), Some((true, y))) => y < x,
                    (Some((false, x)), Some((false, y))) => y > x,
                    _ => false,
                }
            }
            _ => false,
        }
    }
}

pub(super) struct Comparison {
    pub target: String,
    pub call: String,
    pub expected: Expectation,
    pub at: Place,
}

pub(super) struct Check {
    pub at: Place,
    pub key: String,
    pub conditional: bool,
    pub comparison: Option<Comparison>,
}

fn comparison(ctx: &Context<'_>, ix: &Index, c: ExprId) -> Option<Comparison> {
    let (actual, expected, at) = if let ExprKind::Binary { op, lhs, rhs } = ctx.kind(c) {
        let (mut a, mut b) = (ix.origin(ctx, *lhs)?, ix.origin(ctx, *rhs)?);
        let mut op = *op;
        if ctx.value(a).is_some()
            || ctx.float_bits(a).is_some()
            || ctx
                .callee(a)
                .is_some_and(|d| Some(d) == ctx.hir.prelude_def("Some"))
        {
            std::mem::swap(&mut a, &mut b);
            op = match op {
                BinaryOp::Gt => BinaryOp::Lt,
                BinaryOp::Ge => BinaryOp::Le,
                BinaryOp::Lt => BinaryOp::Gt,
                BinaryOp::Le => BinaryOp::Ge,
                x => x,
            };
        }
        let expected = match (op, ctx.value(b)) {
            (BinaryOp::Eq, Some(v)) => Expectation::Equal(v),
            (BinaryOp::Eq, None) if ctx.float_bits(b).is_some() => {
                Expectation::Float(ctx.float_bits(b)?)
            }
            (BinaryOp::Eq, None)
                if ctx
                    .callee(b)
                    .is_some_and(|d| Some(d) == ctx.hir.prelude_def("Some")) =>
            {
                Expectation::SomeValue(value_key(ctx, ix, b, &mut 96)?)
            }
            (
                BinaryOp::Ge | BinaryOp::Gt | BinaryOp::Le | BinaryOp::Lt,
                Some(Value::Integer(n)),
            ) => Expectation::Range(op, n),
            _ => return None,
        };
        (a, expected, b)
    } else if ctx.builtin(ctx.callee(c)?, &["Option"], "is_some") {
        (
            ix.origin(ctx, *ctx.args(c)?.first()?)?,
            Expectation::Present,
            c,
        )
    } else {
        return None;
    };
    let d = ctx.callee(actual)?;
    let m = ctx.hir.defs[d].span?.module;
    if !ctx.trees.contains_key(&m) {
        return None;
    }
    Some(Comparison {
        target: symbol(ctx, d),
        call: value_key(ctx, ix, actual, &mut 96)?,
        expected,
        at: ctx.place(ctx.expr_span(at)),
    })
}

pub(super) fn checks(ctx: &Context<'_>, ix: &Index, body: ExprId) -> Vec<Check> {
    let mut result = Vec::new();
    let mut stack = vec![(body, false)];
    while let Some((id, conditional)) = stack.pop() {
        if let ExprKind::Assert(c) = ctx.kind(id) {
            let comp = comparison(ctx, ix, *c);
            let key = if let Some(ref cmp) = comp {
                format!("{}|{:?}", cmp.call, cmp.expected)
            } else {
                value_key(ctx, ix, *c, &mut 96).unwrap_or_else(|| written(ctx, *c))
            };
            result.push(Check {
                at: ctx.place(ctx.expr_span(id)),
                key,
                conditional,
                comparison: comp,
            });
        }
        for child in ctx.children_now(id).into_iter().rev() {
            let guarded = match ctx.kind(id) {
                ExprKind::If {
                    cond, then_branch, ..
                } => {
                    let known = ix.origin(ctx, *cond).and_then(|c| ctx.value(c));
                    child != *cond
                        && !matches!(known, Some(Value::Bool(b)) if b == (child == *then_branch))
                }
                ExprKind::Match { scrutinee, .. } => child != *scrutinee,
                ExprKind::Escape { expr, .. } => child != *expr,
                ExprKind::Binary {
                    op: BinaryOp::Or | BinaryOp::And,
                    rhs,
                    ..
                } => child == *rhs,
                _ => false,
            };
            stack.push((child, conditional || guarded));
        }
    }
    result
}

pub(super) fn suppression(ctx: &Context<'_>, id: ExprId) -> Option<(String, Place)> {
    let ExprKind::Escape { expr, arms } = ctx.kind(id) else {
        return None;
    };
    if !crate::rules::checks::fallible(ctx, *expr) {
        return None;
    }
    let arm = arms
        .iter()
        .find(|a| a.guard.is_none() && matches!(ctx.hir.pats[a.pat].kind, PatKind::Wild))?;
    let result = ctx.stripped(arm.body);
    if !ctx.constant_fallback(result) && !matches!(ctx.kind(result), ExprKind::Unit) {
        return None;
    }
    let span = ctx.expr_span(id);
    if ctx.trees[&span.module].covering_element(span.range).kind() != SyntaxKind::ESCAPE_EXPR {
        return None;
    }
    // Changing a lookup key does not add a new catcher. Compare how many
    // failures are suppressed for each resolved target in the same function.
    let key = ctx
        .callee(*expr)
        .map(|def| symbol(ctx, def))
        .unwrap_or_else(|| written(ctx, *expr));
    Some((key, ctx.place(ctx.hir.pats[arm.pat].span)))
}
