//! Optional checks for capabilities, handler lifetime and value wrappers.
use super::{Context, flow::Index, functions::Function};
use crate::{
    report::{Finding, Report},
    rule::Rule::*,
};
use emela_resolve::hir::{
    Arm, DefId, DefKind, ExprId, ExprKind, Item, LocalId, PatKind, Res, Stmt, WithItem,
};
use emela_syntax::SyntaxKind;
use emela_types::Ty;

pub(super) fn run(ctx: &Context<'_>, ix: &Index, fns: &[Function<'_>], report: &mut Report) {
    if !report.any(EL301, EL309) {
        return;
    }
    if report.selected(EL302) {
        for f in fns
            .iter()
            .filter(|f| f.ordinary && !ctx.hir.defs[f.def].is_pub && !ix.values.contains(&f.def))
        {
            let Some(uses) = &f.item.sig.uses else {
                continue;
            };
            let Some(actual) = ctx.types.effects.get(f.body) else {
                continue;
            };
            if actual.tags().count() != actual.elems().len() {
                continue;
            }
            for effect in &uses.items {
                if let Res::Def(d) = effect.res
                    && ctx.hir.defs[d].kind == DefKind::Effect
                    && !ctx.hir.is_host_effect(d)
                    && !actual.tags().any(|t| t.def == d)
                {
                    report.push(EL302, || {
                        Finding::lint(EL302, ctx.place(effect.span))
                            .related("function", ctx.place(f.at))
                    });
                }
            }
        }
    }
    if report.selected(EL306) {
        resources(ctx, ix, report);
    }
    for (id, e) in ctx.hir.exprs.iter() {
        if !ctx.trees.contains_key(&e.span.module) {
            continue;
        }
        match &e.kind {
            ExprKind::Escape { expr, arms } if report.selected(EL301) => {
                fallback(ctx, id, *expr, arms, report)
            }
            ExprKind::With { handlers, body } => {
                for item in handlers {
                    if let (Some(v), (Res::Def(d), _)) = (item.bind, item.supplier()) {
                        provider(ctx, ix, item, d, v, *body, report);
                    }
                }
            }
            ExprKind::Match { scrutinee, arms } if report.selected(EL309) && ctx.real_match(id) => {
                option_match(ctx, id, *scrutinee, arms, report);
            }
            _ => {
                if let Some(d) = ctx.callee(id) {
                    if report.selected(EL309)
                        && ctx.builtin(d, &["Option"], "map")
                        && let Some(args) = ctx.args(id)
                        && let [_, fun] = args.as_slice()
                        && let ExprKind::Lambda { params, body } = ctx.kind(*fun)
                        && let [p] = params.as_slice()
                        && ctx.local(ctx.stripped(*body)) == Some(p.local)
                    {
                        report.push(EL309, || {
                            Finding::lint(EL309, ctx.place(e.span))
                                .related("identity_mapping", ctx.place(ctx.expr_span(*fun)))
                        });
                    }
                    if report.selected(EL304)
                        && ctx.builtin(d, &["Std", "State"], "run")
                        && let Some(args) = ctx.args(id)
                        && let [_, lambda] = args.as_slice()
                        && let ExprKind::Lambda { body, .. } = ctx.kind(*lambda)
                    {
                        legacy_read(ctx, *body, id, report);
                    }
                }
            }
        }
    }
}

fn fallback(ctx: &Context<'_>, id: ExprId, expr: ExprId, arms: &[Arm], report: &mut Report) {
    let [arm] = arms else { return };
    if arm.guard.is_some()
        || !matches!(ctx.hir.pats[arm.pat].kind, PatKind::Wild)
        || ctx
            .types
            .errors
            .get(expr)
            .is_none_or(|r| r.tags().count() < 2)
    {
        return;
    }
    let result = ctx.stripped(arm.body);
    if !ctx.constant_fallback(result) {
        return;
    }
    let span = ctx.expr_span(id);
    if ctx.trees[&span.module]
        .covering_element(span.range)
        .ancestors()
        .any(|n| n.kind() == SyntaxKind::HANDLER_RELEASE)
    {
        return;
    }
    report.push(EL301, || {
        Finding::lint(EL301, ctx.place(ctx.hir.pats[arm.pat].span))
            .related("fallible_expression", ctx.place(ctx.expr_span(expr)))
    });
}

fn option_match(
    ctx: &Context<'_>,
    id: ExprId,
    scrutinee: ExprId,
    arms: &[Arm],
    report: &mut Report,
) {
    if arms.len() != 2 || arms.iter().any(|a| a.guard.is_some()) {
        return;
    }
    let some = ctx.hir.prelude_def("Some");
    let none = ctx.hir.prelude_def("None");
    let mut unwrap = false;
    let mut rebuilt = false;
    let mut kept_none = false;
    for a in arms {
        let PatKind::Ctor {
            res: Res::Def(d),
            args,
            ..
        } = &ctx.hir.pats[a.pat].kind
        else {
            return;
        };
        let result = ctx.stripped(a.body);
        if Some(*d) == none {
            kept_none = ctx.refers_to(result, none);
        }
        if Some(*d) == some
            && let Some([inner]) = args.as_deref()
            && let PatKind::Bind(v) = ctx.hir.pats[inner.pat].kind
        {
            unwrap = ctx.local(result) == Some(v);
            rebuilt = some.is_some()
                && ctx.callee(result) == some
                && ctx
                    .args(result)
                    .is_some_and(|args| matches!(&args[..], [e] if ctx.local(*e) == Some(v)));
        }
    }
    if (unwrap && some.is_some() && ctx.callee(scrutinee) == some) || (rebuilt && kept_none) {
        report.push(EL309, || {
            Finding::lint(EL309, ctx.place(ctx.expr_span(id)))
                .related("option_input", ctx.place(ctx.expr_span(scrutinee)))
        });
    }
}

fn operation(
    ctx: &Context<'_>,
    call: ExprId,
    module: &str,
    effect: &str,
    name: &str,
) -> Option<ExprId> {
    let head = ctx.head(call)?;
    let op = *ctx.types.ops.get(head)?;
    let def = &ctx.hir.defs[op];
    if def.name != name || !ctx.builtin(def.parent?, &["Std", module], effect) {
        return None;
    }
    let ExprKind::Field { base, .. } = ctx.kind(head) else {
        return None;
    };
    Some(*base)
}

fn provider(
    ctx: &Context<'_>,
    ix: &Index,
    item: &WithItem,
    d: DefId,
    v: LocalId,
    body: ExprId,
    report: &mut Report,
) {
    let uses = ix.uses_of(v);
    let state = ctx.builtin(d, &["Std", "State"], "State");
    if uses.is_empty()
        && item.label.is_none()
        && item.by.is_none()
        && let Some(Item::Handler(h)) = ctx.hir.item(d)
        && h.init.is_none()
        && h.release.is_none()
        && (!h.is_intrinsic || state)
        && item
            .args
            .as_ref()
            .is_none_or(|a| a.args.iter().all(|arg| ctx.pure(arg.value)))
    {
        ctx.emit(report, EL303, item.span);
    }
    if state && report.selected(EL304) && !uses.is_empty() {
        let read = |receiver: &ExprId| {
            let call = *ix.receivers.get(receiver)?;
            (operation(ctx, call, "State", "State", "get") == Some(*receiver)).then_some(call)
        };
        if let Some(first) = read(&uses[0])
            && uses.iter().skip(1).all(|e| read(e).is_some())
        {
            report.push(EL304, || {
                Finding::lint(EL304, ctx.place(item.span))
                    .related("read", ctx.place(ctx.expr_span(first)))
            });
        }
    }
    if report.selected(EL305)
        && (ctx.builtin(d, &["Std", "Task"], "Tasks") || ctx.builtin(d, &["Std", "Task"], "Group"))
    {
        discarded_task(ctx, ix, v, body, report);
    }
}

// The older State.run supplies the effect by name. Unknown calls may update
// it indirectly, so accept only a straight-line body of known reads.
fn legacy_read(ctx: &Context<'_>, body: ExprId, id: ExprId, report: &mut Report) {
    let mut read = None;
    for e in ctx.walk(body, true) {
        match ctx.kind(e) {
            ExprKind::Call { .. } => {
                if let Some(base) = operation(ctx, e, "State", "State", "get")
                    // `state <- State[T]` lowers to an ambient Use at each
                    // reference. A captured outer capability is a Local.
                    && let ExprKind::Use { effect: Res::Def(d), .. } = ctx.kind(base)
                    && ctx.builtin(*d, &["Std", "State"], "State")
                {
                    read = Some(e);
                } else {
                    return;
                }
            }
            ExprKind::With { .. }
            | ExprKind::Lambda { .. }
            | ExprKind::Binary {
                op: emela_resolve::hir::BinaryOp::Pipe,
                ..
            } => return,
            _ => {}
        }
    }
    if let Some(e) = read {
        report.push(EL304, || {
            Finding::lint(EL304, ctx.place(ctx.expr_span(id)))
                .related("read", ctx.place(ctx.expr_span(e)))
        });
    }
}

fn discarded_task(ctx: &Context<'_>, ix: &Index, v: LocalId, body: ExprId, report: &mut Report) {
    let ExprKind::Block(b) = ctx.kind(body) else {
        return;
    };
    // No call or wait may intervene between launch and group exit.
    if let Some(tail) = b.tail
        && !matches!(
            ctx.kind(tail),
            ExprKind::Unit | ExprKind::Lit(_) | ExprKind::Path(_)
        )
    {
        return;
    }
    let call = match b.stmts.last() {
        Some(Stmt::Let { pat, value, .. })
            if match ctx.hir.pats[*pat].kind {
                PatKind::Wild => true,
                PatKind::Bind(x) => ix.uses_of(x).is_empty(),
                _ => false,
            } =>
        {
            *value
        }
        Some(Stmt::Expr(e)) => *e,
        _ => return,
    };
    if let Some(base) = operation(ctx, call, "Task", "Tasks", "start")
        .or_else(|| operation(ctx, call, "Task", "TaskGroup", "start"))
        && ctx.local(base) == Some(v)
    {
        report.push(EL305, || {
            Finding::lint(EL305, ctx.place(ctx.expr_span(call)))
                .related("group", ctx.place(ctx.hir.locals[v].span))
        });
    }
}

// A with block already releases its handlers. Only inspect ownership at the
// declaration: a matching acquire/cleanup API on the same external handle.
fn resources(ctx: &Context<'_>, ix: &Index, report: &mut Report) {
    for (def, item) in ctx.hir.items.iter() {
        let Item::Handler(h) = item else {
            continue;
        };
        let (Some(at), Some(init), Some(ctor), None) =
            (ctx.hir.defs[def].span, h.init, h.ctor, h.release.as_ref())
        else {
            continue;
        };
        if !ctx.trees.contains_key(&at.module) {
            continue;
        }
        let ExprKind::Block(block) = ctx.kind(init) else {
            continue;
        };
        let Some(make) = block.tail else { continue };
        if ctx.callee(make) != Some(ctor) {
            continue;
        }
        for field in ctx.args(make).unwrap_or_default() {
            let Some(call) = ix.origin(ctx, field) else {
                continue;
            };
            let Some(open) = ctx.callee(call) else {
                continue;
            };
            let Some(Ty::Named(con, _)) = ctx.types.exprs.get(call) else {
                continue;
            };
            let ty = ctx.types.ty_table.def(*con);
            let Some(Item::Type(t)) = ctx.hir.item(ty) else {
                continue;
            };
            if t.ctor.is_some() || t.is_intrinsic {
                continue;
            }
            let Some(origin) = ctx.hir.defs[open].span else {
                continue;
            };
            if !ctx.trees.contains_key(&origin.module) {
                continue;
            }
            let name = ctx.hir.defs[open].name.as_str();
            let Some(close) = [
                ("open", "close"),
                ("acquire", "release"),
                ("connect", "disconnect"),
                ("allocate", "free"),
            ]
            .into_iter()
            .find_map(|(prefix, other)| {
                let suffix = name.strip_prefix(prefix)?;
                (suffix.is_empty() || suffix.starts_with('_')).then(|| format!("{other}{suffix}"))
            }) else {
                continue;
            };
            let Some(cleanup) = ctx.hir.modules[origin.module].items.iter().find_map(|&d| {
                let data = &ctx.hir.defs[d];
                if data.name != close || data.kind != DefKind::Fn {
                    return None;
                }
                let Ty::Fn(sig) = &ctx.types.sigs.get(d)?.scheme.ty else {
                    return None;
                };
                (sig.params.len() == 1
                    && sig.params.first() == ctx.types.exprs.get(call)
                    && sig.ret == Ty::UNIT)
                    .then_some(data.span)
                    .flatten()
            }) else {
                continue;
            };
            if ctx.walk(init, true).any(|e| {
                ctx.callee(e)
                    .is_some_and(|d| ctx.hir.defs[d].span == Some(cleanup))
            }) {
                continue;
            }
            report.push(EL306, || {
                Finding::lint(EL306, ctx.place(at))
                    .related("acquired_handle", ctx.place(ctx.expr_span(call)))
                    .related("cleanup", ctx.place(cleanup))
            });
            break;
        }
    }
}
