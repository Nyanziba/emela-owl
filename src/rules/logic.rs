//! Small exact facts about primitive values. A comparison is useful only when
//! its operands refer to one immutable binding and a concrete bound. No
//! algebraic rewrites across overflow, division, effects or user comparisons.
use super::{Context, checks, flow::Index, functions::Function};
use crate::{
    report::{Finding, Report},
    rule::Rule::*,
};
use emela_resolve::hir::{
    BinaryOp::{self, *},
    ExprId, ExprKind as E, LocalId, UnaryOp,
};
use emela_types::{Prim, Ty};
use std::collections::{HashMap, HashSet};

type Bounds = (i128, i128);
fn bounds(ctx: &Context<'_>, id: ExprId) -> Option<Bounds> {
    let Ty::Prim(p) = ctx.types.exprs.get(id)? else {
        return None;
    };
    Some(match p {
        Prim::Int => (i32::MIN.into(), i32::MAX.into()),
        Prim::Int64 => (i64::MIN.into(), i64::MAX.into()),
        Prim::UInt8 => (0, u8::MAX.into()),
        Prim::UInt => (0, u32::MAX.into()),
        Prim::UInt64 => (0, u64::MAX.into()),
        _ => return None,
    })
}

#[derive(Clone, PartialEq)]
struct Values(Vec<Bounds>);
impl Values {
    fn inside(&self, other: &Self) -> Self {
        let mut parts = vec![];
        for &(a, b) in &self.0 {
            for &(c, d) in &other.0 {
                let start = a.max(c);
                let end = b.min(d);
                if start <= end {
                    parts.push((start, end));
                }
            }
        }
        Self(parts)
    }
    fn inverse(&self, (lo, hi): Bounds) -> Self {
        let mut start = lo;
        let mut parts = vec![];
        for &(a, b) in &self.0 {
            if a > start {
                parts.push((start, a - 1));
            }
            start = b + 1;
        }
        if start <= hi {
            parts.push((start, hi));
        }
        Self(parts)
    }
    fn single(&self) -> Option<i128> {
        match self.0.as_slice() {
            [(a, b)] if a == b => Some(*a),
            _ => None,
        }
    }
    fn none(&self) -> bool {
        self.0.is_empty()
    }
}
#[derive(Clone, PartialEq)]
struct Fact {
    v: LocalId,
    all: Bounds,
    values: Values,
}
impl Fact {
    fn for_branch(mut self, yes: bool) -> Self {
        if !yes {
            self.values = self.values.inverse(self.all);
        }
        self
    }
    fn truth(&self) -> Option<bool> {
        if self.values.none() {
            Some(false)
        } else if self.values.0 == [self.all] {
            Some(true)
        } else {
            None
        }
    }
}

pub(super) fn reversed(op: BinaryOp) -> BinaryOp {
    match op {
        Le => Ge,
        Ge => Le,
        Lt => Gt,
        Gt => Lt,
        _ => op,
    }
}
fn atom(ctx: &Context<'_>, ix: &Index, id: ExprId) -> Option<Fact> {
    if let Some(v) = ix.alias(ctx, id)
        && ctx.types.exprs.get(id) == Some(&Ty::BOOL)
    {
        return Some(Fact {
            v,
            all: (0, 1),
            values: Values(vec![(1, 1)]),
        });
    }
    let E::Binary { op, lhs, rhs } = *ctx.kind(id) else {
        return None;
    };
    let left = ix.origin(ctx, lhs)?;
    let right = ix.origin(ctx, rhs)?;
    let constant = |e| Eval { ctx, ix }.int(e, &Env::new(), &mut 32);
    let (key, op, bound) = if ctx.local(lhs).is_some()
        && (ctx.local(rhs).is_none() || boolean(ctx, right).is_some() || constant(right).is_some())
    {
        (lhs, op, right)
    } else {
        (rhs, reversed(op), left)
    };
    let v = ix.alias(ctx, key)?;
    let (all, n) = if let Some(all) = bounds(ctx, key) {
        (all, constant(bound)?)
    } else if ctx.types.exprs.get(key) == Some(&Ty::BOOL) {
        ((0, 1), boolean(ctx, bound)? as i128)
    } else {
        return None;
    };
    let (lo, hi) = all;
    if !(lo..=hi).contains(&n) {
        return None;
    }
    let interval = match op {
        Lt => (lo, n - 1),
        Le => (lo, n),
        Gt => (n + 1, hi),
        Ge => (n, hi),
        Eq | Ne => (n, n),
        _ => return None,
    };
    let mut values = Values(vec![interval]).inside(&Values(vec![all]));
    if op == Ne {
        values = values.inverse(all);
    }
    Some(Fact { v, all, values })
}
fn fact(ctx: &Context<'_>, ix: &Index, id: ExprId, budget: &mut u16) -> Option<Fact> {
    *budget = budget.checked_sub(1)?;
    // A stored comparison observes immutable operands. Never reinterpret
    // two separate calls as observations of the same value.
    if ctx.local(id).is_some()
        && let Some(origin) = ix.origin(ctx, id)
        && matches!(ctx.kind(origin), E::Binary { .. } | E::Unary { .. })
        && let Some(test) = fact(ctx, ix, origin, budget)
    {
        return Some(test);
    }
    match *ctx.kind(id) {
        E::Unary {
            op: UnaryOp::Not,
            operand,
        } => Some(fact(ctx, ix, operand, budget)?.for_branch(false)),
        E::Binary {
            op: op @ (And | Or),
            lhs,
            rhs,
        } => {
            let a = fact(ctx, ix, lhs, budget)?.for_branch(op == And);
            let b = fact(ctx, ix, rhs, budget)?.for_branch(op == And);
            if a.v != b.v {
                return None;
            }
            let values = a.values.inside(&b.values);
            Some(Fact { values, ..a }.for_branch(op == And))
        }
        _ => atom(ctx, ix, id),
    }
}
fn boolean(ctx: &Context<'_>, id: ExprId) -> Option<bool> {
    if ctx.refers_to(id, ctx.yes) {
        Some(true)
    } else if ctx.refers_to(id, ctx.no) {
        Some(false)
    } else {
        None
    }
}

type Env = HashMap<LocalId, (Values, ExprId)>;
struct Eval<'a, 's> {
    ctx: &'a Context<'s>,
    ix: &'a Index,
}
impl Eval<'_, '_> {
    fn int(&self, id: ExprId, env: &Env, budget: &mut u16) -> Option<i128> {
        *budget = budget.checked_sub(1)?;
        let ctx = self.ctx;
        if let Some(v) = self.ix.alias(ctx, id)
            && let Some((values, _)) = env.get(&v)
            && let Some(n) = values.single()
        {
            return Some(n);
        }
        let id = self.ix.origin(ctx, id)?;
        if let Some(n) = checks::integer(ctx, id) {
            return Some(n);
        }
        let (lo, hi) = bounds(ctx, id)?;
        let n = match *ctx.kind(id) {
            E::Binary { op, lhs, rhs } => {
                math(op, self.int(lhs, env, budget)?, self.int(rhs, env, budget)?)?
            }
            E::Unary {
                op: UnaryOp::Neg,
                operand,
            } => self.int(operand, env, budget)?.checked_neg()?,
            _ => return None,
        };
        (lo..=hi).contains(&n).then_some(n)
    }
    fn truth(&self, id: ExprId, env: &Env, budget: &mut u16) -> Option<bool> {
        *budget = budget.checked_sub(1)?;
        let ctx = self.ctx;
        if let Some(b) = self.ix.origin(ctx, id).and_then(|e| boolean(ctx, e)) {
            return Some(b);
        }
        if let Some(f) = fact(ctx, self.ix, id, &mut 64) {
            if let Some((known, _)) = env.get(&f.v) {
                if known.inside(&f.values).none() {
                    return Some(false);
                }
                if known.inside(&f.values.inverse(f.all)).none() {
                    return Some(true);
                }
            }
            if let Some(b) = f.truth() {
                return Some(b);
            }
        }
        let E::Binary { op, lhs, rhs } = *ctx.kind(id) else {
            if let E::Unary {
                op: UnaryOp::Not,
                operand,
            } = *ctx.kind(id)
            {
                return Some(!self.truth(operand, env, budget)?);
            }
            return None;
        };
        if matches!(op, And | Or) {
            let p = self.truth(lhs, env, budget);
            let q = self.truth(rhs, env, budget);
            return match (p, q) {
                (Some(x), Some(y)) => Some(if op == And { x && y } else { x || y }),
                (Some(x), _) | (_, Some(x)) if x == (op == Or) => Some(x),
                _ => None,
            };
        }
        if matches!(op, Eq | Ne | Le | Ge | Lt | Gt)
            && ctx.primitive_eq(lhs)
            && let Some(a) = self.ix.alias(ctx, lhs)
            && self.ix.alias(ctx, rhs) == Some(a)
        {
            return Some(matches!(op, Eq | Le | Ge));
        }
        if matches!(op, Eq | Ne)
            && ctx.primitive_eq(lhs)
            && let (Some(x), Some(y)) = (ctx.value(lhs), ctx.value(rhs))
        {
            return Some((x == y) == (op == Eq));
        }
        if !matches!(op, Eq | Ne | Le | Ge | Lt | Gt) {
            return None;
        }
        let x = self.int(lhs, env, budget)?;
        let y = self.int(rhs, env, budget)?;
        Some(match op {
            Eq => x == y,
            Ne => x != y,
            Le => x <= y,
            Ge => x >= y,
            Lt => x < y,
            _ => x > y,
        })
    }
    fn size(&self, e: ExprId, env: &Env, depth: u8) -> Option<i128> {
        let ctx = self.ctx;
        let e = self.ix.origin(ctx, e)?;
        if let E::List { elems, rest: None } = ctx.kind(e) {
            return Some(elems.len() as i128);
        }
        let d = ctx.callee(e)?;
        let a = ctx.args(e)?;
        if ctx.builtin(d, &["Std", "Array"], "empty") {
            Some(0)
        } else if ctx.builtin(d, &["Std", "Array"], "repeat") {
            Some(self.int(*a.get(1)?, env, &mut 32)?.max(0))
        } else if ctx.builtin(d, &["Std", "Array"], "from_list") {
            self.size(*a.first()?, env, depth.checked_sub(1)?)
        } else {
            None
        }
    }
    fn numeric(&self, id: ExprId, env: &Env, report: &mut Report) {
        let ctx = self.ctx;
        if let E::Unary {
            op: UnaryOp::Neg,
            operand,
        } = *ctx.kind(id)
            && let Some((lo, _)) = bounds(ctx, id)
            && lo < 0
            && self.int(operand, env, &mut 64) == Some(lo)
        {
            report.push(EL617, || {
                Finding::lint(EL617, ctx.place(ctx.expr_span(id))).message(format!(
                    "Negating the minimum signed integer {lo} wraps to itself."
                ))
            });
        }
        if let E::Binary {
            op: op @ (Add | Sub | Mul | Div | Rem),
            lhs,
            rhs,
        } = *ctx.kind(id)
            && let Some((lo, hi)) = bounds(ctx, id)
            && let Some(b) = self.int(rhs, env, &mut 64)
        {
            if matches!(op, Div | Rem) && b == 0 {
                report.push(EL615, || {
                    let mut finding = Finding::lint(EL615, ctx.place(ctx.expr_span(rhs)));
                    if let Some(v) = self.ix.alias(ctx, rhs)
                        && let Some((_, test)) = env.get(&v)
                    {
                        finding = finding.related("zero_path", ctx.place(ctx.expr_span(*test)));
                    }
                    finding
                });
            } else if let Some(a) = self.int(lhs, env, &mut 64) {
                let overflow = math(op, a, b).is_some_and(|n| n < lo || n > hi)
                    || (op == Mul && lo == 0 && b > 0 && a > hi / b);
                if overflow {
                    report.push(EL617, || {
                        Finding::lint(EL617, ctx.place(ctx.expr_span(id))).message(format!(
                            "Integer arithmetic wraps outside the range {lo}..={hi}."
                        ))
                    });
                }
            }
        }
        if !report.selected(EL616) {
            return;
        }
        let Some(d) = ctx.callee(id) else { return };
        let set = ctx.builtin(d, &["Std", "Array"], "set");
        if !(set
            || ctx.builtin(d, &["Std", "Array"], "get")
            || ctx.builtin(d, &["List"], "get")
            || ctx.builtin(d, &["Std", "Bytes"], "get"))
        {
            return;
        }
        let Some(a) = ctx.args(id) else { return };
        let [list, index, ..] = a.as_slice() else {
            return;
        };
        let Some(i) = self.int(*index, env, &mut 64) else {
            return;
        };
        let n = self.size(*list, env, 8);
        if i < 0 || n.is_some_and(|n| i >= n) {
            let size = n.map_or(String::new(), |n| format!(" (length {n})"));
            let what = if set {
                "raises a defect"
            } else {
                "returns None"
            };
            report.push(EL616, || {
                Finding::lint(EL616, ctx.place(ctx.expr_span(*index)))
                    .message(format!(
                        "Index {i} is outside this collection{size}. This operation {what}."
                    ))
                    .related("collection", ctx.place(ctx.expr_span(*list)))
            });
        }
    }
}
fn math(op: BinaryOp, a: i128, b: i128) -> Option<i128> {
    match op {
        Add => a.checked_add(b),
        Sub => a.checked_sub(b),
        Mul => a.checked_mul(b),
        Div => a.checked_div(b),
        Rem => a.checked_rem(b),
        _ => None,
    }
}

fn branch(ctx: &Context<'_>, ix: &Index, env: &Env, cond: ExprId, yes: bool) -> Env {
    let mut out = env.clone();
    // A true conjunction or a false disjunction constrains both operands.
    // In the other direction, combine only alternatives on the same value.
    let mut pending = vec![(cond, yes)];
    for _ in 0..64 {
        let Some((id, take)) = pending.pop() else {
            break;
        };
        let origin = ix.origin(ctx, id).unwrap_or(id);
        match *ctx.kind(origin) {
            E::Unary {
                op: UnaryOp::Not,
                operand,
            } => {
                pending.push((operand, !take));
            }
            E::Binary {
                op: op @ (And | Or),
                lhs,
                rhs,
            } if take == (op == And) => {
                pending.push((rhs, take));
                pending.push((lhs, take));
            }
            _ => {
                let Some(f) = fact(ctx, ix, id, &mut 64).map(|f| f.for_branch(take)) else {
                    continue;
                };
                let values = out
                    .get(&f.v)
                    .map_or_else(|| f.values.clone(), |(known, _)| known.inside(&f.values));
                if !values.none() && (out.len() < 64 || out.contains_key(&f.v)) {
                    out.insert(f.v, (values, cond));
                }
            }
        }
    }
    out
}

fn unreachable_check(ctx: &Context<'_>, body: ExprId, cause: ExprId, report: &mut Report) {
    if report.selected(EL607)
        && let Some(id) = ctx
            .walk(body, false)
            .find(|&e| matches!(ctx.kind(e), E::Assert(_)))
    {
        report.push(EL607, || {
            Finding::lint(EL607, ctx.place(ctx.expr_span(id)))
                .related("excluded_by", ctx.place(ctx.expr_span(cause)))
        });
    }
}
pub(super) fn identity(ctx: &Context<'_>, id: ExprId) -> Option<ExprId> {
    match *ctx.kind(id) {
        E::If {
            cond,
            then_branch,
            else_branch: Some(other),
        } if ctx.refers_to(ctx.sole_expr(then_branch)?, ctx.yes)
            && ctx.refers_to(ctx.sole_expr(other)?, ctx.no) =>
        {
            Some(cond)
        }
        E::Unary {
            op: UnaryOp::Not,
            operand,
        } => match *ctx.kind(operand) {
            E::Unary {
                op: UnaryOp::Not,
                operand,
            } => Some(operand),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn run(ctx: &Context<'_>, ix: &Index, fns: &[Function<'_>], report: &mut Report) {
    if !(report.any(EL611, EL619) || report.selected(EL603) || report.selected(EL607)) {
        return;
    }
    let eval = Eval { ctx, ix };
    let mut roots = Vec::new();
    let mut seen = HashSet::new();
    for f in fns {
        roots.push((f.body, ctx.tests.contains(&f.def), Some(f)));
    }
    // Collect other evaluation roots (constants, handler operations, impls)
    // independently, so a short-circuited operand is never treated as a root.
    let mut inner = HashSet::new();
    for (e, data) in ctx.hir.exprs.iter() {
        if ctx.trees.contains_key(&data.span.module) {
            inner.extend(ctx.hir.child_exprs(e));
        }
    }
    for (id, e) in ctx.hir.exprs.iter() {
        if ctx.trees.contains_key(&e.span.module) && !inner.contains(&id) {
            roots.push((id, false, None));
        }
    }
    for (root, test, owner) in roots {
        let mut stack = vec![(root, Env::new(), false)];
        while let Some((id, env, nested)) = stack.pop() {
            if !seen.insert(id) {
                continue;
            }
            eval.numeric(id, &env, report);
            if !test
                && owner.is_some_and(|f| !f.synthetic && ctx.sole_expr(f.body) == Some(id))
                && matches!(
                    ctx.kind(id),
                    E::Binary {
                        op: Eq | Ne | Lt | Le | Gt | Ge,
                        ..
                    }
                )
                && let Some(yes) = eval.truth(id, &env, &mut 96)
            {
                ctx.emit(report, if yes { EL611 } else { EL612 }, ctx.expr_span(id));
            }
            if identity(ctx, id).is_some() {
                ctx.emit(report, EL619, ctx.expr_span(id));
            }
            if let Some(f) = owner
                && f.ordinary
                && ctx.callee(id) == Some(f.def)
                && ctx.pure(id)
                && ctx.pure(f.body)
                && let Some(a) = ctx.args(id)
                && a.len() == f.item.sig.params.len()
                && a.iter()
                    .zip(&f.item.sig.params)
                    .all(|(&e, p)| ix.alias(ctx, e) == Some(p.local))
                && !f.item.sig.is_suspend
            {
                report.push(EL618, || {
                    Finding::lint(EL618, ctx.place(ctx.expr_span(id)))
                        .related("definition", ctx.place(f.at))
                });
            }
            match *ctx.kind(id) {
                E::Assert(c) => {
                    let simple = match *ctx.kind(c) {
                        E::Binary { op: And | Or, .. } => true,
                        E::Binary { lhs, rhs, .. } => [lhs, rhs].iter().any(|&e| {
                            matches!(
                                ctx.kind(e),
                                E::Binary { .. }
                                    | E::Unary {
                                        op: UnaryOp::Not,
                                        ..
                                    }
                            )
                        }),
                        E::Unary {
                            op: UnaryOp::Not,
                            operand,
                        } => matches!(ctx.kind(operand), E::Binary { .. }),
                        _ => false,
                    };
                    let proved = simple && eval.truth(c, &Env::new(), &mut 96) == Some(true);
                    if proved {
                        ctx.emit(report, EL603, ctx.expr_span(id));
                    }
                    stack.push((c, env, proved));
                }
                E::If {
                    cond,
                    then_branch,
                    else_branch,
                } => {
                    let known = eval.truth(cond, &env, &mut 96);
                    if known == Some(false)
                        && let Some(f) = fact(ctx, ix, cond, &mut 64)
                        && let Some((_, earlier)) = env.get(&f.v)
                        && f.truth().is_none()
                    {
                        report.push(EL613, || {
                            Finding::lint(EL613, ctx.place(ctx.expr_span(cond)))
                                .related("earlier_condition", ctx.place(ctx.expr_span(*earlier)))
                        });
                    } else if !test
                        && let Some(yes) = known
                        && owner.is_some_and(|f| !f.synthetic)
                        && (!matches!(ctx.kind(cond), E::Binary { op: And | Or, .. })
                            || eval.truth(cond, &Env::new(), &mut 96).is_none())
                        && ctx.trees[&ctx.expr_span(id).module]
                            .covering_element(ctx.expr_span(id).range)
                            .kind()
                            == emela_syntax::SyntaxKind::IF_EXPR
                    {
                        let rule = if yes { EL611 } else { EL612 };
                        report.push(rule, || {
                            let mut d = Finding::lint(rule, ctx.place(ctx.expr_span(cond)))
                                .message(format!(
                                    "This condition is always {yes} when execution reaches it."
                                ));
                            if let Some(f) = fact(ctx, ix, cond, &mut 64)
                                && let Some((_, source)) = env.get(&f.v)
                            {
                                d = d.related(
                                    "earlier_condition",
                                    ctx.place(ctx.expr_span(*source)),
                                );
                            }
                            d
                        });
                    }
                    for (child, yes) in [(Some(then_branch), true), (else_branch, false)] {
                        if let Some(child) = child {
                            if known == Some(!yes) {
                                if test {
                                    unreachable_check(ctx, child, cond, report);
                                }
                            } else {
                                stack.push((child, branch(ctx, ix, &env, cond, yes), false));
                            }
                        }
                    }
                    stack.push((cond, env, false));
                }
                E::Binary {
                    op: op @ (And | Or),
                    lhs,
                    rhs,
                } => {
                    let a = atom(ctx, ix, lhs);
                    let b = atom(ctx, ix, rhs);
                    if a.is_some() && a == b {
                        report.push(EL614, || {
                            Finding::lint(EL614, ctx.place(ctx.expr_span(rhs)))
                                .related("first_condition", ctx.place(ctx.expr_span(lhs)))
                        });
                    } else if !nested && let Some(yes) = eval.truth(id, &Env::new(), &mut 96) {
                        ctx.emit(report, if yes { EL611 } else { EL612 }, ctx.expr_span(id));
                    }
                    if eval.truth(lhs, &env, &mut 64) != Some(op == Or) {
                        stack.push((rhs, branch(ctx, ix, &env, lhs, op == And), nested));
                    } else if test {
                        unreachable_check(ctx, rhs, lhs, report);
                    }
                    stack.push((lhs, env, nested));
                }
                E::Block(ref block) => {
                    let mut prior = None;
                    let mut path = env;
                    for child in block
                        .stmts
                        .iter()
                        .filter_map(super::flow::statement)
                        .chain(block.tail)
                    {
                        if let Some(cause) = prior {
                            if test {
                                unreachable_check(ctx, child, cause, report);
                            }
                            continue;
                        }
                        stack.push((child, path.clone(), false));
                        if matches!(ctx.kind(child), E::Fail(_))
                            || ctx.is_todo(child)
                            || ctx.panic.is_some() && ctx.callee(child) == ctx.panic
                        {
                            prior = Some(child);
                        } else if let E::If {
                            cond,
                            then_branch,
                            else_branch: None,
                        } = *ctx.kind(child)
                            && let Some(exit) = ctx.sole_expr(then_branch)
                            && (matches!(ctx.kind(exit), E::Fail(_))
                                || ctx.panic.is_some() && ctx.callee(exit) == ctx.panic)
                        {
                            path = branch(ctx, ix, &path, cond, false);
                        }
                    }
                    for stmt in &block.stmts {
                        if let emela_resolve::hir::Stmt::LocalFn(f) = stmt {
                            stack.push((f.body, Env::new(), false));
                        }
                    }
                }
                _ => {
                    for child in ctx.hir.child_exprs(id) {
                        stack.push((child, env.clone(), nested));
                    }
                }
            }
        }
    }
}

// A failure sentinel is only ambiguous when a successful result can have
// that value. Look for a witness in a small, total integer body with simple
// failure guards. Unknown paths cannot establish such a witness.
pub(super) fn possible_result(
    ctx: &Context<'_>,
    ix: &Index,
    f: &Function<'_>,
    expected: &super::flow::Value,
) -> bool {
    use super::flow::Value;
    let E::Block(body) = ctx.kind(f.body) else {
        return false;
    };
    let Some(result) = body.tail else {
        return false;
    };
    if body.stmts.is_empty() && ctx.value(result).as_ref() == Some(expected) {
        return true;
    }
    let [p] = f.item.sig.params.as_slice() else {
        return false;
    };
    let Value::Integer(n) = *expected else {
        return false;
    };
    let Some(Ty::Fn(ty)) = ctx.types.sigs.get(f.def).map(|s| &s.scheme.ty) else {
        return false;
    };
    if ty.params != [Ty::Prim(Prim::Int)] || ty.ret != Ty::Prim(Prim::Int) {
        return false;
    }
    let eval = Eval { ctx, ix };
    for value in [0, 1, -1, n] {
        if i32::try_from(value).is_err() {
            continue;
        }
        let env = HashMap::from([(p.local, (Values(vec![(value, value)]), result))]);
        if body.stmts.iter().all(|s| {
            let emela_resolve::hir::Stmt::Expr(e) = s else {
                return false;
            };
            let E::If {
                cond,
                else_branch: None,
                ..
            } = *ctx.kind(*e)
            else {
                return false;
            };
            atom(ctx, ix, cond).is_some() && eval.truth(cond, &env, &mut 64) == Some(false)
        }) && eval.int(result, &env, &mut 64) == Some(n)
        {
            return true;
        }
    }
    false
}
