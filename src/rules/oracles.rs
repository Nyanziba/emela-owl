//! Test checks use resolved project calls, not function names. Examples that
//! reach a function indirectly never prove the absence of coverage.
use super::{
    Context, checks,
    flow::{Index, Value, statement},
    functions::Function,
};
use crate::{
    report::{Finding, Report},
    rule::Rule::*,
};
use emela_resolve::hir::{
    BinaryOp, DefId, ExprId, ExprKind, Item, Literal, PatKind, Span, Stmt, int_literal_value,
};
use emela_types::Ty;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
struct Examples {
    calls: Vec<ExprId>,
    asserted: Vec<ExprId>,
    handled: bool,
    literal_pairs: HashMap<(Value, Value), Span>,
}

pub(super) fn run(ctx: &Context<'_>, ix: &Index, fns: &[Function<'_>], report: &mut Report) {
    if ctx.tests.is_empty()
        || !(report.selected(EL202) || report.selected(EL623) || report.any(EL211, EL217))
    {
        return;
    }
    let mut calls: HashMap<DefId, Examples> = HashMap::new();
    let mut flow = Checks {
        ctx,
        ix,
        cache: HashMap::new(),
        active: HashSet::new(),
    };
    for f in fns.iter().filter(|f| ctx.tests.contains(&f.def)) {
        let mut stack = vec![(f.body, false, false)];
        let mut ignored = None;
        while let Some((id, mut asserted, handled)) = stack.pop() {
            match ctx.kind(id) {
                ExprKind::Assert(c) => {
                    asserted = true;
                    if let ExprKind::Binary {
                        op: BinaryOp::Eq,
                        lhs,
                        rhs,
                    } = ctx.kind(*c)
                    {
                        compare(ctx, ix, *lhs, *rhs, id, &mut calls, report);
                    }
                }
                ExprKind::Escape { expr, arms } => {
                    stack.push((*expr, asserted, true));
                    for arm in arms {
                        stack.push((arm.body, asserted, handled));
                        if let Some(g) = arm.guard {
                            stack.push((g, asserted, handled));
                        }
                    }
                    continue;
                }
                ExprKind::Rejoin { expr, .. } => {
                    stack.push((*expr, asserted, true));
                    continue;
                }
                ExprKind::Block(b) => {
                    for stmt in &b.stmts {
                        let v = match stmt {
                            Stmt::Expr(value) => *value,
                            Stmt::Let { pat, value, .. }
                                if matches!(ctx.hir.pats[*pat].kind, PatKind::Wild) =>
                            {
                                *value
                            }
                            _ => continue,
                        };
                        if ctx.types.exprs.get(v) == Some(&Ty::BOOL) {
                            ignored.get_or_insert(v);
                        }
                    }
                }
                _ => {}
            }
            if let Some(def) = ctx.callee(id) {
                let e = calls.entry(def).or_default();
                e.calls.push(id);
                if asserted {
                    e.asserted.push(id);
                }
                e.handled |= handled;
            }
            stack.extend(
                ctx.children_now(id)
                    .into_iter()
                    .rev()
                    .map(|child| (child, asserted, handled)),
            );
        }
        if !(report.selected(EL215) || report.selected(EL216)) {
            continue;
        }
        match flow.summary(f.body, 0) {
            Proof::SomePaths(missed) => report.push(EL215, || {
                Finding::lint(EL215, ctx.place(missed)).related("test", ctx.place(f.at))
            }),
            Proof::None => {
                let last = if let ExprKind::Block(b) = ctx.kind(f.body) {
                    b.tail
                } else {
                    None
                };
                if let Some(call) = ignored.or(last)
                    && (ignored.is_some() || ctx.types.exprs.get(call) == Some(&Ty::UNIT))
                    && let Some(body) = flow.helper(call)
                    && ctx.pure(call)
                    && matches!(flow.summary(body, 0), Proof::None)
                {
                    report.push(EL216, || {
                        Finding::lint(EL216, ctx.place(ctx.expr_span(call)))
                            .related("helper_body", ctx.place(ctx.expr_span(body)))
                    });
                }
            }
            _ => {}
        }
    }
    let indirect = indirect_examples(ctx, ix, &calls);
    for f in fns.iter().filter(|f| f.ordinary && !f.synthetic) {
        let Some(e) = calls.get(&f.def) else {
            continue;
        };
        if report.selected(EL202) || report.selected(EL623) {
            example_table(ctx, f, e, report);
        }
        if e.asserted.len() < 2 || indirect.contains(&f.def) || ix.values.contains(&f.def) {
            continue;
        }
        if !e.handled
            && let Some(fails) = &f.item.sig.fails
            && !fails.items.is_empty()
            && !ctx.analysis.modules.is_test(f.at.module)
        {
            report.push(EL213, || {
                Finding::lint(EL213, ctx.place(fails.span)).related(
                    "successful_example",
                    ctx.place(ctx.expr_span(e.asserted[0])),
                )
            });
        }
        if report.selected(EL214) {
            boundary(ctx, f, e, report);
        }
    }
}

// A test helper or callback can supply an extra boundary value or exercise a
// failure behind an escape. Do not infer missing cases from just the direct
// examples in that situation. Include nested bodies only to withhold a claim,
// never as evidence that an assertion ran.
fn indirect_examples(
    ctx: &Context<'_>,
    ix: &Index,
    examples: &HashMap<DefId, Examples>,
) -> HashSet<DefId> {
    let direct: HashSet<_> = examples
        .values()
        .flat_map(|e| e.calls.iter().copied())
        .collect();
    let mut indirect = HashSet::new();
    let mut pending: Vec<_> = ctx.tests.iter().copied().collect();
    let mut visited = HashSet::new();
    while let Some(def) = pending.pop() {
        if !visited.insert(def) {
            continue;
        }
        let Some(Item::Fn(f)) = ctx.hir.item(def) else {
            continue;
        };
        let Some(body) = f.body else { continue };
        if !ctx.trees.contains_key(&ctx.expr_span(body).module) {
            continue;
        }
        for id in ctx.walk(body, true) {
            if let Some(d) = ctx.callee(id) {
                if !direct.contains(&id) && examples.contains_key(&d) {
                    indirect.insert(d);
                }
                pending.push(d);
            } else if let Some(d) = ctx.resolved(id)
                && ix.values.contains(&d)
            {
                pending.push(d);
            }
        }
    }
    indirect
}

fn compare(
    ctx: &Context<'_>,
    ix: &Index,
    left: ExprId,
    right: ExprId,
    at: ExprId,
    calls: &mut HashMap<DefId, Examples>,
    report: &mut Report,
) {
    let (Some(a), Some(b)) = (ix.origin(ctx, left), ix.origin(ctx, right)) else {
        return;
    };
    for (call, expected) in [(a, b), (b, a)] {
        if let Some(def) = ctx.callee(call)
            && let Some(args) = ctx.args(call)
            && let [arg] = args.as_slice()
            && let (Some(input), Some(output)) = (ctx.value(*arg), ctx.value(expected))
        {
            calls
                .entry(def)
                .or_default()
                .literal_pairs
                .entry((input, output))
                .or_insert(ctx.expr_span(at));
        }
    }
    if !ctx.primitive_eq(left) {
        return;
    }
    if let (Some(l), Some(r)) = (ctx.local(left), ctx.local(right))
        && l != r
        && (a == b || ctx.local(a).is_some() && ctx.local(a) == ctx.local(b))
    {
        report.push(EL217, || {
            Finding::lint(EL217, ctx.place(ctx.expr_span(at)))
                .related("shared_value", ctx.place(ctx.expr_span(a)))
        });
        return;
    }
    if a == b
        || ctx.callee(a).is_none()
        || ctx.callee(a) != ctx.callee(b)
        || !ctx.pure(a)
        || !ctx.pure(b)
    {
        return;
    }
    let (Some(xs), Some(ys)) = (ctx.args(a), ctx.args(b)) else {
        return;
    };
    if xs.is_empty() {
        // A direct f() == f() can be a repeatability probe. Require an
        // explicit binding for a nullary actual or expected value.
        if a == left && b == right {
            return;
        }
        // A nullary external or intrinsic operation could observe host state.
        let Some(target) = ctx.callee(a).and_then(|d| ctx.hir.item(d)) else {
            return;
        };
        if !matches!(target, Item::Fn(f) if f.body.is_some() && !f.is_external && !f.is_intrinsic) {
            return;
        }
    }
    if xs.len() != ys.len()
        || !xs.iter().zip(&ys).all(|(&x, &y)| {
            let (Some(x), Some(y)) = (ix.origin(ctx, x), ix.origin(ctx, y)) else {
                return false;
            };
            ctx.types.exprs.get(x) == ctx.types.exprs.get(y)
                && (x == y
                    || ctx.local(x).is_some_and(|v| Some(v) == ctx.local(y))
                    || ctx.value(x).is_some_and(|v| Some(v) == ctx.value(y)))
        })
    {
        return;
    }
    let (Some(ha), Some(hb)) = (ctx.head(a), ctx.head(b)) else {
        return;
    };
    if ctx.types.type_args.get(ha) != ctx.types.type_args.get(hb)
        || ctx.types.type_rows.get(ha) != ctx.types.type_rows.get(hb)
    {
        return;
    }
    report.push(EL211, || {
        Finding::lint(EL211, ctx.place(ctx.expr_span(at)))
            .related("actual_call", ctx.place(ctx.expr_span(a)))
            .related("expected_call", ctx.place(ctx.expr_span(b)))
    });
}

fn example_table(ctx: &Context<'_>, f: &Function<'_>, e: &Examples, report: &mut Report) {
    if e.literal_pairs.len() < 2 {
        return;
    }
    let [param] = f.item.sig.params.as_slice() else {
        return;
    };
    let Some(body) = ctx.sole_expr(f.body) else {
        return;
    };
    let mut matches = Vec::new();
    let mut overrides = Vec::new();
    let mut record = |input: Value, output: ExprId| {
        let edge = match &input {
            Value::Text(s) => s.is_empty(),
            Value::Integer(n) => (-1..=1).contains(n),
            Value::Bool(_) => true,
        };
        if let Some(result) = ctx.value(ctx.stripped(output))
            && let Some(&at) = e.literal_pairs.get(&(input, result))
        {
            matches.push(at);
            if !edge {
                overrides.push(at);
            }
        }
    };
    let mut rest = body;
    if let ExprKind::Match { scrutinee, arms } = ctx.kind(body) {
        if !ctx.real_match(body) || ctx.local(*scrutinee) != Some(param.local) {
            return;
        }
        let Some((last, cases)) = arms.split_last() else {
            return;
        };
        if !matches!(ctx.hir.pats[last.pat].kind, PatKind::Wild) || last.guard.is_some() {
            return;
        }
        for arm in cases {
            if arm.guard.is_some() {
                return;
            }
            let value = match &ctx.hir.pats[arm.pat].kind {
                PatKind::Lit(Literal::Int(n)) => {
                    if let Some(n) = int_literal_value(n) {
                        Value::Integer(n)
                    } else {
                        return;
                    }
                }
                PatKind::Lit(Literal::String(s)) => Value::Text(s.clone()),
                _ => return,
            };
            record(value, arm.body);
        }
        rest = ctx.stripped(last.body);
    } else {
        while let ExprKind::If {
            cond,
            then_branch,
            else_branch: Some(other),
        } = ctx.kind(rest)
        {
            let ExprKind::Binary {
                op: BinaryOp::Eq,
                lhs,
                rhs,
            } = ctx.kind(*cond)
            else {
                return;
            };
            if ctx.local(*lhs) != Some(param.local) {
                return;
            }
            let Some(value) = ctx.value(*rhs) else { return };
            record(value, *then_branch);
            rest = ctx.stripped(*other);
        }
    }
    if matches.len() >= 2
        && (ctx.is_todo(rest) || ctx.callee(rest).is_some_and(|d| Some(d) == ctx.panic))
    {
        report.push(EL202, || {
            Finding::lint(EL202, ctx.place(f.at))
                .related("matching_test", ctx.place(matches[0]))
                .related("another_test", ctx.place(matches[1]))
                .related("fallback", ctx.place(ctx.expr_span(rest)))
        });
    } else if overrides.len() >= 2
        && ctx
            .walk(rest, false)
            .any(|e| ctx.local(e) == Some(param.local))
        && !matches!(ctx.kind(rest), ExprKind::Path(_))
    {
        report.push(EL623, || {
            Finding::lint(EL623, ctx.place(f.at))
                .related("matching_test", ctx.place(overrides[0]))
                .related("another_test", ctx.place(overrides[1]))
                .related("general_case", ctx.place(ctx.expr_span(rest)))
        });
    }
}

fn boundary(ctx: &Context<'_>, f: &Function<'_>, e: &Examples, report: &mut Report) {
    for id in ctx.walk(f.body, false) {
        let ExprKind::Binary {
            op: BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge,
            lhs,
            rhs,
        } = ctx.kind(id)
        else {
            continue;
        };
        let Some((slot, limit)) = [(*lhs, *rhs), (*rhs, *lhs)].into_iter().find_map(|(a, b)| {
            let local = ctx.local(a)?;
            Some((
                f.item.sig.params.iter().position(|p| p.local == local)?,
                checks::integer(ctx, b)?,
            ))
        }) else {
            continue;
        };
        let mut low = None;
        let mut high = None;
        let mut valid = true;
        for &call in &e.calls {
            let Some(value) = ctx
                .types
                .calls
                .get(call)
                .and_then(|a| a.get(slot))
                .copied()
                .flatten()
                .and_then(|arg| checks::integer(ctx, arg))
            else {
                valid = false;
                break;
            };
            match value.cmp(&limit) {
                std::cmp::Ordering::Less => {
                    low.get_or_insert(call);
                }
                std::cmp::Ordering::Greater => {
                    high.get_or_insert(call);
                }
                std::cmp::Ordering::Equal => {
                    valid = false;
                    break;
                }
            }
        }
        if valid && let (Some(a), Some(b)) = (low, high) {
            report.push(EL214, || {
                Finding::lint(EL214, ctx.place(ctx.expr_span(id)))
                    .related("below", ctx.place(ctx.expr_span(a)))
                    .related("above", ctx.place(ctx.expr_span(b)))
            });
            return;
        }
    }
}

// Summarise only normal exits. Raising a defect or failing the test cannot
// produce a false pass. Unknown callbacks and cycles are not proven empty.
#[derive(Clone, Copy)]
enum Proof {
    None,
    Always,
    SomePaths(Span),
    Unknown,
}

impl Proof {
    fn then(self, next: Self) -> Self {
        match (self, next) {
            (Self::Always, _) | (_, Self::Always) => Self::Always,
            (Self::Unknown, _) | (_, Self::Unknown) => Self::Unknown,
            (Self::SomePaths(at), _) | (_, Self::SomePaths(at)) => Self::SomePaths(at),
            _ => Self::None,
        }
    }
    fn alternatives(paths: impl IntoIterator<Item = (Self, Span)>) -> Self {
        let mut checked = false;
        let mut missing = None;
        for (proof, at) in paths {
            match proof {
                Self::Always => checked = true,
                Self::None => {
                    missing.get_or_insert(at);
                }
                Self::SomePaths(at) => {
                    checked = true;
                    missing.get_or_insert(at);
                }
                Self::Unknown => return Self::Unknown,
            }
        }
        if checked {
            missing.map_or(Self::Always, Self::SomePaths)
        } else {
            Self::None
        }
    }
}

struct Checks<'a> {
    ctx: &'a Context<'a>,
    ix: &'a Index,
    cache: HashMap<ExprId, Proof>,
    active: HashSet<ExprId>,
}

impl Checks<'_> {
    fn helper(&self, id: ExprId) -> Option<ExprId> {
        let head = self.ctx.head(id)?;
        if let Some(local) = self.ctx.local(head) {
            return self.ix.functions.get(&local).copied();
        }
        let d = self.ctx.resolved(head)?;
        let Item::Fn(f) = self.ctx.hir.item(d)? else {
            return None;
        };
        let body = f.body?;
        self.ctx
            .trees
            .contains_key(&self.ctx.expr_span(body).module)
            .then_some(body)
    }

    fn summary(&mut self, id: ExprId, depth: usize) -> Proof {
        if let Some(&p) = self.cache.get(&id) {
            return p;
        }
        if depth >= 192 || !self.active.insert(id) {
            return Proof::Unknown;
        }
        let ctx = self.ctx;
        let child = depth + 1;
        let proof = match ctx.kind(id) {
            ExprKind::Assert(_) | ExprKind::Fail(_) => Proof::Always,
            ExprKind::Escape { .. } | ExprKind::Divert(_) | ExprKind::Rejoin { .. } => {
                Proof::Unknown
            }
            ExprKind::If {
                cond,
                then_branch,
                else_branch,
            } => {
                let before = self.summary(*cond, child);
                let a = (
                    self.summary(*then_branch, child),
                    ctx.expr_span(*then_branch),
                );
                let b = else_branch.map_or((Proof::None, ctx.expr_span(*cond)), |e| {
                    (self.summary(e, child), ctx.expr_span(e))
                });
                match self.ix.origin(ctx, *cond).and_then(|c| ctx.value(c)) {
                    Some(Value::Bool(true)) => before.then(a.0),
                    Some(Value::Bool(false)) => before.then(b.0),
                    _ => before.then(Proof::alternatives([a, b])),
                }
            }
            ExprKind::Match { scrutinee, arms } if ctx.real_match(id) => {
                let before = self.summary(*scrutinee, child);
                before
                    .then(Proof::alternatives(arms.iter().map(|a| {
                        (self.summary(a.body, child), ctx.expr_span(a.body))
                    })))
            }
            ExprKind::Block(b) => b
                .stmts
                .iter()
                .filter_map(statement)
                .chain(b.tail)
                .fold(Proof::None, |p, e| p.then(self.summary(e, child))),
            ExprKind::Lambda { .. } => Proof::None,
            ExprKind::Call { .. }
            | ExprKind::Binary {
                op: BinaryOp::Pipe, ..
            } => {
                let def = ctx.callee(id);
                if def.is_some() && (def == ctx.panic || def == ctx.todo)
                    || ctx.types.errors.get(id).is_some_and(|r| !r.is_empty())
                {
                    Proof::Always
                } else if let Some(body) = self.helper(id) {
                    let mut proof = self.summary(body, child);
                    for arg in ctx.args(id).unwrap_or_default() {
                        proof = proof.then(self.summary(arg, child));
                    }
                    proof
                } else if def.is_some_and(|d| matches!(ctx.hir.item(d), Some(Item::Ctor(_)))) {
                    Proof::None
                } else {
                    Proof::Unknown
                }
            }
            ExprKind::Binary {
                op: BinaryOp::And | BinaryOp::Or,
                lhs,
                rhs,
            } => {
                let first = self.summary(*lhs, child);
                let rest = self.summary(*rhs, child);
                first.then(Proof::alternatives([
                    (Proof::None, ctx.expr_span(*lhs)),
                    (rest, ctx.expr_span(*rhs)),
                ]))
            }
            _ => ctx
                .children_now(id)
                .into_iter()
                .fold(Proof::None, |p, e| p.then(self.summary(e, child))),
        };
        self.active.remove(&id);
        self.cache.insert(id, proof);
        proof
    }
}
