//! Local simplifications and private interfaces. A review finding describes
//! the evidence, never the author's intent.
use super::{
    Context,
    flow::{Index, Value},
    functions::Function,
};
use crate::{
    report::{Finding, Report},
    rule::Rule::*,
};
use emela_resolve::hir::{ExprId, ExprKind, PatKind, Span, Stmt};
use emela_syntax::ast::HasAttrs;
use emela_types::{ParamKind, Ty};

pub(super) fn run(ctx: &Context<'_>, ix: &Index, functions: &[Function<'_>], report: &mut Report) {
    if ![EL201, EL206, EL207, EL208, EL307, EL308]
        .into_iter()
        .any(|r| report.selected(r))
    {
        return;
    }
    for f in functions.iter().filter(|f| f.ordinary && !f.synthetic) {
        let single = ctx.sole_expr(f.body);
        let params = &f.item.sig.params;
        if let Some(id) = single {
            if !params.is_empty()
                && !ix.values.contains(&f.def)
                && params.iter().all(|p| {
                    !ctx.hir.locals[p.local].name.starts_with('_')
                        && !ctx.hir.locals[p.local].name.is_empty()
                        && ix.uses_of(p.local).is_empty()
                })
                && ctx.constant_fallback(id)
            {
                report.push(EL201, || {
                    Finding::lint(EL201, ctx.place(ctx.expr_span(id))).related(
                        "unused_parameter",
                        ctx.place(ctx.hir.locals[params[0].local].span),
                    )
                });
            }
            if report.selected(EL208) {
                doc(ctx, f, id, report);
            }
        }
        if report.selected(EL207)
            && let ExprKind::Block(b) = ctx.kind(f.body)
            && let Some(Stmt::Let {
                pat,
                ty: None,
                value,
            }) = b.stmts.last()
            && let PatKind::Bind(v) = ctx.hir.pats[*pat].kind
            && let Some(tail) = b.tail
            && ctx.local(tail) == Some(v)
            && ix.uses_of(v) == [tail]
            && !matches!(
                ctx.kind(*value),
                ExprKind::Lambda { .. } | ExprKind::Use { .. }
            )
        {
            report.push(EL207, || {
                Finding::lint(EL207, ctx.place(ctx.hir.pats[*pat].span))
                    .related("immediate_return", ctx.place(ctx.expr_span(tail)))
            });
        }
        if ctx.hir.defs[f.def].is_pub || ix.values.contains(&f.def) {
            continue;
        }
        let type_params = &f.item.sig.type_params;
        if type_params.is_empty() {
            continue;
        }
        if let (Some(v), [param], [tp]) = (
            single.and_then(|id| ctx.local(id)),
            params.as_slice(),
            type_params.as_slice(),
        ) && v == param.local
            && f.signature.params.len() == 1
            && !f.signature.params[0].traits.is_empty()
            && let Ty::Fn(sig) = &f.signature.ty
            && sig.params == [Ty::Bound(0)]
            && sig.ret == Ty::Bound(0)
            && let Some((_, bound)) = tp.bounds.first()
        {
            report.push(EL308, || {
                Finding::lint(EL308, ctx.place(*bound))
                    .related("unchanged_result", ctx.place(ctx.expr_span(f.body)))
            });
        }
        if (report.selected(EL206) || report.selected(EL307))
            && f.signature.params.len() == type_params.len()
            && f.signature.params.iter().all(|p| p.kind == ParamKind::Type)
        {
            specializations(ctx, ix, f, report);
        }
    }
}

fn specializations(ctx: &Context<'_>, ix: &Index, f: &Function<'_>, report: &mut Report) {
    let Some(calls) = ix.calls.get(&f.def) else {
        return;
    };
    let mut uses = Vec::new();
    for &id in calls {
        let at = ctx.expr_span(id);
        if at.module == f.at.module && ctx.expr_span(f.body).range.contains_range(at.range) {
            continue;
        }
        let Some(args) = ctx.head(id).and_then(|h| ctx.types.type_args.get(h)) else {
            return;
        };
        if args.len() != f.signature.params.len() || args.is_empty() {
            return;
        }
        for ty in args {
            let mut concrete = true;
            ty.visit(&mut |t| {
                if matches!(
                    t,
                    Ty::Bound(_)
                        | Ty::Var(_)
                        | Ty::Set(..)
                        | Ty::Cap(..)
                        | Ty::Fn(_)
                        | Ty::Error
                        | Ty::Never
                ) {
                    concrete = false;
                }
            });
            if !concrete {
                return;
            }
        }
        uses.push((at, args));
    }
    if uses.len() < 2 {
        if calls.len() == 1
            && let [(at, _)] = uses.as_slice()
            && let Some(expr) = pass_through(ctx, f)
        {
            report.push(EL206, || {
                let message = "This private generic function only passes arguments through and has one concrete call site.";
                Finding::lint(EL206, ctx.place(f.at))
                    .message(message.into())
                    .related("only_call", ctx.place(*at))
                    .related("returned_arguments", ctx.place(ctx.expr_span(expr)))
            });
        }
        return;
    }
    let (at, first) = uses[0];
    if first.len() == 1 && uses.iter().all(|(_, a)| *a == first) {
        report.push(EL206, || {
            Finding::lint(EL206, ctx.place(f.at))
                .related("first_call", ctx.place(at))
                .related("another_call", ctx.place(uses[1].0))
        });
    }
    if first.len() == 2
        && uses.iter().all(|(_, a)| a[0] == a[1])
        && let Some((other, _)) = uses.iter().find(|(_, a)| *a != first)
    {
        report.push(EL307, || {
            Finding::lint(EL307, ctx.place(f.at))
                .related("paired_arguments", ctx.place(at))
                .related("other_specialization", ctx.place(*other))
        });
    }
}

// One example alone says little about specialization. With only one call
// site require an unconstrained parameter and transparent value forwarding.
fn pass_through(ctx: &Context<'_>, f: &Function<'_>) -> Option<ExprId> {
    let [param] = f.item.sig.type_params.as_slice() else {
        return None;
    };
    let Ty::Fn(sig) = &f.signature.ty else {
        return None;
    };
    if !param.bounds.is_empty() || !sig.uses.is_empty() || !sig.fails.is_empty() {
        return None;
    }
    let expr = ctx.sole_expr(f.body)?;
    let arguments = match ctx.kind(expr) {
        ExprKind::Tuple(items) => items.as_slice(),
        ExprKind::List { elems, rest: None } if elems.len() == 1 => elems.as_slice(),
        ExprKind::Path(_) => std::slice::from_ref(&expr),
        _ => return None,
    };
    let mut generic = false;
    for &e in arguments {
        let local = ctx.local(e)?;
        let i = f.item.sig.params.iter().position(|p| p.local == local)?;
        generic |= sig.params.get(i) == Some(&Ty::Bound(0));
    }
    generic.then_some(expr)
}

fn doc(ctx: &Context<'_>, f: &Function<'_>, id: ExprId, report: &mut Report) {
    let (Some(actual), Some(decl)) = (ctx.value(id), &f.decl) else {
        return;
    };
    for doc in decl.doc_comments() {
        let s = doc
            .text()
            .trim_start_matches('#')
            .trim()
            .trim_end_matches(['.', '。']);
        let lower = s.to_ascii_lowercase();
        let Some(expected) = lower
            .strip_prefix("always returns ")
            .or_else(|| lower.strip_prefix("returns "))
            .or_else(|| {
                lower
                    .strip_prefix("常に")
                    .and_then(|s| s.strip_suffix("を返す"))
            })
        else {
            continue;
        };
        let value = match expected.trim() {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            n => {
                if let Ok(i) = n.parse::<i128>() {
                    Value::Integer(i)
                } else {
                    continue;
                }
            }
        };
        if actual != value {
            let at = Span {
                module: f.at.module,
                range: doc.text_range(),
            };
            report.push(EL208, || {
                Finding::lint(EL208, ctx.place(ctx.expr_span(id)))
                    .related("documented_value", ctx.place(at))
            });
            break;
        }
    }
}
