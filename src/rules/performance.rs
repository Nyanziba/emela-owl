//! Candidates for measurement. Resolve library identities and track loop
//! binders. Do not infer cost or purity from spelling or from a lambda alone.
use super::{
    Context,
    flow::{Index, Value, statement},
    functions::Function,
};
use crate::{
    report::{Finding, Report},
    rule::Rule::*,
};
use emela_resolve::hir::{
    BinaryOp, DefId, ExprId, ExprKind, LocalId, LocalKind, Span, Stmt, StrPart,
};
use emela_types::Ty;
use std::collections::{HashMap, HashSet};

#[derive(Hash, PartialEq, Eq)]
enum Input {
    Local(LocalId),
    Const(Value),
}
#[derive(Hash, PartialEq, Eq)]
enum Operation {
    Call(DefId),
    Arithmetic(BinaryOp),
}
#[derive(Hash, PartialEq, Eq)]
struct Key<'a> {
    op: Operation,
    args: Vec<Input>,
    ty: &'a Ty,
}

fn computation<'a>(ctx: &'a Context<'a>, ix: &Index, id: ExprId) -> Option<Key<'a>> {
    if !ctx.pure(id) {
        return None;
    }
    let (op, args, ty) = match ctx.kind(id) {
        ExprKind::Binary {
            op: op @ (BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem),
            lhs,
            rhs,
        } if ctx.primitive_eq(id) => (
            Operation::Arithmetic(*op),
            vec![*lhs, *rhs],
            ctx.types.exprs.get(id)?,
        ),
        _ => {
            let d = ctx.callee(id)?;
            let known = |m: &[&str], n: &str| ctx.builtin(d, m, n);
            let lib = ["length", "reverse", "sort", "sum"]
                .iter()
                .any(|n| known(&["List"], n))
                || known(&["String"], "length")
                || known(&["String"], "chars")
                || known(&["Std", "Array"], "to_list")
                || known(&["Std", "Array"], "reverse");
            let project = ctx.hir.defs[d]
                .span
                .is_some_and(|s| ctx.trees.contains_key(&s.module));
            let ty = ctx.types.exprs.get(ctx.head(id)?)?;
            let Ty::Fn(sig) = ty else { return None };
            if !(lib || project)
                || !sig.uses.is_empty()
                || !sig.fails.is_empty()
                || sig.ret == Ty::UNIT
                || sig.ret == Ty::Never
                || sig.params.is_empty()
            {
                return None;
            }
            (Operation::Call(d), ctx.args(id)?, ty)
        }
    };
    let mut inputs = Vec::new();
    for e in args {
        let origin = ix.origin(ctx, e)?;
        if let Some(value) = ctx.value(origin) {
            inputs.push(Input::Const(value));
        } else if let Some(v) = ctx.local(origin).or_else(|| ctx.local(e)) {
            inputs.push(Input::Local(v));
        } else {
            return None;
        }
    }
    Some(Key {
        op,
        args: inputs,
        ty,
    })
}

fn repeated(ctx: &Context<'_>, ix: &Index, id: ExprId, report: &mut Report) {
    let ExprKind::Block(b) = ctx.kind(id) else {
        return;
    };
    let mut found = HashMap::new();
    let mut emitted = HashSet::new();
    for value in b.stmts.iter().filter_map(statement).chain(b.tail) {
        // Inspect operands that execute eagerly, not the inside of a guard,
        // branch, callback, nested block or assertion.
        let mut todo = vec![value];
        while let Some(e) = todo.pop() {
            if let Some(key) = computation(ctx, ix, e) {
                let original = *found.entry(key).or_insert(e);
                if original != e && emitted.insert(original) {
                    report.push(EL402, || {
                        Finding::lint(EL402, ctx.place(ctx.expr_span(e)))
                            .related("first_evaluation", ctx.place(ctx.expr_span(original)))
                    });
                }
            }
            match ctx.kind(e) {
                ExprKind::Binary {
                    op: BinaryOp::And | BinaryOp::Or,
                    ..
                } => {}
                ExprKind::Binary { lhs, rhs, .. } => todo.extend([*rhs, *lhs]),
                ExprKind::Tuple(es) => todo.extend(es.iter().rev()),
                _ => {}
            }
        }
    }
}

struct Loop {
    body: ExprId,
    // Destructured parameters are introduced before the callback body.
    // Include the pattern when asking whether a local varies per iteration.
    scope: ExprId,
    params: Vec<LocalId>,
    function: Option<DefId>,
    step: Option<LocalId>,
    source: Option<LocalId>,
    fold: bool,
}

impl Loop {
    fn new(body: ExprId) -> Self {
        Self {
            body,
            scope: body,
            params: Vec::new(),
            function: None,
            step: None,
            source: None,
            fold: false,
        }
    }
}

fn inspect_loop(ctx: &Context<'_>, ix: &Index, lp: &Loop, report: &mut Report) {
    let body = lp.body;
    let scope = ctx.expr_span(lp.scope);
    let span = ctx.expr_span(body);
    let invariant =
        |v| !lp.params.contains(&v) && !scope.range.contains_range(ctx.hir.locals[v].span.range);
    let constant = |arg| ctx.value(arg).is_some() || ctx.local(arg).is_some_and(invariant);
    let mut top = vec![body];
    if let ExprKind::Block(b) = ctx.kind(body) {
        top = b.stmts.iter().filter_map(statement).chain(b.tail).collect();
    }
    for e in top {
        if !ctx.pure(e) {
            continue;
        }
        let literal = |id| {
            matches!(ctx.kind(id), ExprKind::List { elems, rest: None }
                if !elems.is_empty() && elems.iter().copied().all(constant))
        };
        let array = ctx.callee(e).is_some_and(|d| {
            if let Some(args) = ctx.args(e) {
                (ctx.builtin(d, &["Std", "Array"], "from_list")
                    && matches!(&args[..], [xs] if literal(*xs) || constant(*xs)))
                    || (ctx.builtin(d, &["Std", "Array"], "repeat")
                        && args.into_iter().all(constant))
            } else {
                false
            }
        });
        if literal(e) || array {
            report.push(EL401, || {
                Finding::lint(EL401, ctx.place(ctx.expr_span(e)))
                    .related("iteration", ctx.place(span))
            });
        } else if let Some(key) = computation(ctx, ix, e)
            && matches!(key.op, Operation::Call(_))
            && key.args.iter().all(|v| match v {
                Input::Local(l) => invariant(*l),
                Input::Const(_) => true,
            })
            && ctx
                .args(e)
                .is_some_and(|args| args.into_iter().all(constant))
        {
            report.push(EL403, || {
                Finding::lint(EL403, ctx.place(ctx.expr_span(e)))
                    .related("iteration", ctx.place(span))
            });
        }
    }

    if !report.selected(EL405) {
        return;
    }
    let mut check = |expr, acc| {
        let Some(value) = ix.origin(ctx, expr) else {
            return;
        };
        let extended = match ctx.kind(value) {
            ExprKind::Interpolated(parts) => {
                parts.len() >= 2
                    && parts
                        .iter()
                        .any(|p| matches!(p, StrPart::Interp(e) if ctx.local(*e) == Some(acc)))
            }
            _ => {
                ctx.callee(value)
                    .is_some_and(|d| ctx.builtin(d, &["String"], "append"))
                    && ctx
                        .args(value)
                        .is_some_and(|args| args.into_iter().any(|a| ctx.local(a) == Some(acc)))
            }
        };
        if extended && ctx.types.locals.get(acc) == Some(&Ty::STRING) {
            report.push(EL405, || {
                Finding::lint(EL405, ctx.place(ctx.expr_span(value)))
                    .related("accumulator", ctx.place(ctx.hir.locals[acc].span))
            });
        }
    };
    if lp.fold {
        if let Some(&param) = lp.params.first() {
            let tail = match ctx.kind(body) {
                ExprKind::Block(b) => b.tail,
                _ => Some(body),
            };
            if let Some(id) = tail {
                check(id, param);
            }
        }
    } else if lp.step.is_some() || lp.function.is_some() {
        for id in ctx.walk(body, false) {
            if let Some(head) = ctx.head(id)
                && (lp.step.is_some() && ctx.local(head) == lp.step
                    || lp.function.is_some() && ctx.resolved(head) == lp.function)
                && let Some(args) = ctx.args(id)
            {
                for (expr, &acc) in args.into_iter().zip(&lp.params) {
                    check(expr, acc);
                }
            }
        }
    }
}

fn collection_loop(ctx: &Context<'_>, id: ExprId, d: DefId) -> Option<Loop> {
    let name = ctx.hir.defs[d].name.as_str();
    if !matches!(
        name,
        "map"
            | "filter"
            | "fold"
            | "each"
            | "any"
            | "all"
            | "find"
            | "flat_map"
            | "filter_map"
            | "find_index"
    ) || !(ctx.builtin(d, &["List"], name) || ctx.builtin(d, &["Std", "Array"], name))
    {
        return None;
    }
    let args = ctx.args(id)?;
    let ExprKind::Lambda { params, body } = ctx.kind(*args.last()?) else {
        return None;
    };
    Some(Loop {
        scope: *args.last()?,
        params: params.iter().map(|p| p.local).collect(),
        source: ctx.local(*args.first()?),
        fold: name == "fold",
        ..Loop::new(*body)
    })
}

fn round_trip(ctx: &Context<'_>, id: ExprId, outer: DefId, report: &mut Report) {
    let module = &["Std", "Array"];
    let inverse = if ctx.builtin(outer, module, "from_list") {
        "to_list"
    } else if ctx.builtin(outer, module, "to_list") {
        "from_list"
    } else {
        return;
    };
    if let Some(args) = ctx.args(id)
        && let [inner] = args.as_slice()
        && ctx
            .callee(*inner)
            .is_some_and(|d| ctx.builtin(d, module, inverse))
    {
        report.push(EL404, || {
            Finding::lint(EL404, ctx.place(ctx.expr_span(id)))
                .related("first_conversion", ctx.place(ctx.expr_span(*inner)))
        });
    }
}

pub(super) fn run(ctx: &Context<'_>, ix: &Index, fns: &[Function<'_>], report: &mut Report) {
    if !report.any(EL401, EL406) {
        return;
    }
    let mut loops = vec![];
    for (id, e) in ctx.hir.exprs.iter() {
        if !ctx.trees.contains_key(&e.span.module) {
            continue;
        }
        if let Some(d) = ctx.callee(id) {
            if report.selected(EL404) {
                round_trip(ctx, id, d, report);
            }
            if let Some(lp) = collection_loop(ctx, id, d) {
                loops.push(lp);
            }
        }
        let ExprKind::Block(b) = &e.kind else {
            continue;
        };
        if report.selected(EL402) && !ctx.analysis.modules.is_test(e.span.module) {
            repeated(ctx, ix, id, report);
        }
        for s in &b.stmts {
            let Stmt::LocalFn(f) = s else { continue };
            let local = &ctx.hir.locals[f.local];
            #[cfg(not(feature = "emela-0-29"))]
            if local.is_made_by_for() {
                if let ExprKind::Match { arms, .. } = ctx.kind(f.body)
                    && let Some(a) = arms.first()
                    && let ExprKind::Block(on_yield) = ctx.kind(a.body)
                    && let Some(Stmt::Expr(actual)) = on_yield.stmts.get(1)
                {
                    let mut params = Vec::new();
                    if let Some(Stmt::Let { pat, .. }) = on_yield.stmts.first()
                        && let emela_resolve::hir::PatKind::Bind(v) = ctx.hir.pats[*pat].kind
                    {
                        params.push(v);
                    }
                    loops.push(Loop {
                        scope: f.body,
                        params,
                        ..Loop::new(*actual)
                    });
                }
                continue;
            }
            if local.kind == LocalKind::Loop {
                loops.push(Loop {
                    step: Some(f.local),
                    params: f.sig.params.iter().map(|p| p.local).collect(),
                    ..Loop::new(f.body)
                });
            }
        }
    }
    for f in fns {
        if ctx
            .walk(f.body, false)
            .any(|e| ctx.callee(e) == Some(f.def))
        {
            loops.push(Loop {
                function: Some(f.def),
                params: f.item.sig.params.iter().map(|p| p.local).collect(),
                ..Loop::new(f.body)
            });
        }
    }
    let mut spans: Vec<_> = loops
        .iter()
        .map(|lp| (ctx.expr_span(lp.body), lp))
        .collect();
    spans.sort_by_key(|(at, _)| {
        (
            at.module,
            at.range.start(),
            std::cmp::Reverse(at.range.end()),
        )
    });
    let mut outer: Vec<(Span, Option<LocalId>)> = Vec::new();
    for (at, lp) in spans {
        while outer
            .last()
            .is_some_and(|(p, _)| p.module != at.module || !p.range.contains_range(at.range))
        {
            outer.pop();
        }
        if let Some(&(parent, source)) = outer.last()
            && (outer.len() >= 2 || source.is_some() && source == lp.source)
        {
            report.push(EL406, || {
                Finding::lint(EL406, ctx.place(at)).related("outer_iteration", ctx.place(parent))
            });
        }
        inspect_loop(ctx, ix, lp, report);
        outer.push((at, lp.source));
    }
}
