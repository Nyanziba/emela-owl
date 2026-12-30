//! Produce edits only for diagnostics that survived rule selection. A match
//! in lowered code is insufficient: require an exact written source range.
use super::{Context, diff::interface, flow::Value, functions::Function, logic};
use crate::{
    fix::Edit,
    report::Report,
    rule::Rule::{self, *},
};
use emela_resolve::hir::{BinaryOp, ExprId, ExprKind as E, Res, Span, Stmt};
use emela_types::{Prim, Ty};
use std::{collections::HashSet, path::Path};

fn scalar(ctx: &Context<'_>, value: ExprId) -> bool {
    ctx.walk(value, true).all(|id| {
        ctx.primitive_eq(id)
            && ctx.pure(id)
            && match ctx.kind(id) {
                E::Lit(_) | E::Path(Res::Local(_)) | E::Unary { .. } => true,
                E::Path(_) => ctx.refers_to(id, ctx.yes) || ctx.refers_to(id, ctx.no),
                E::Binary {
                    op: BinaryOp::Pipe, ..
                } => false,
                E::Binary {
                    op: BinaryOp::Div | BinaryOp::Rem,
                    rhs,
                    ..
                } => matches!(ctx.value(*rhs),Some(Value::Integer(n)) if n>0),
                E::Binary { .. } => true,
                _ => false,
            }
    })
}

fn temporary(ctx: &Context<'_>, f: &Function<'_>, src: &str) -> Option<(Span, usize, String)> {
    let E::Block(b) = ctx.kind(f.body) else {
        return None;
    };
    let [
        Stmt::Let {
            pat,
            ty: None,
            value,
        },
    ] = b.stmts.as_slice()
    else {
        return None;
    };
    let name = ctx.hir.pats[*pat].span;
    let rhs = ctx.expr_span(*value);
    let tail = ctx.expr_span(b.tail?);
    let before = src.get(usize::from(name.range.end())..usize::from(rhs.range.start()))?;
    let between = src.get(usize::from(rhs.range.end())..usize::from(tail.range.start()))?;
    if before.trim() != "="
        || !between.trim().is_empty()
        || !between.contains('\n')
        || src.get(std::ops::Range::from(name.range))?
            != src.get(std::ops::Range::from(tail.range))?
        || !scalar(ctx, *value)
    {
        return None;
    }
    Some((
        name,
        tail.range.end().into(),
        src.get(std::ops::Range::from(rhs.range))?.to_owned(),
    ))
}

// Require a resolved local option and a single binding returned unchanged.
// The standard map has no other operation to preserve in this case.
fn identity_map(ctx: &Context<'_>, id: ExprId) -> Option<ExprId> {
    if !matches!(ctx.kind(id), E::Call { .. }) || !ctx.builtin(ctx.callee(id)?, &["Option"], "map")
    {
        return None;
    }
    let args = ctx.args(id)?;
    let [input, lambda] = args.as_slice() else {
        return None;
    };
    let E::Lambda { body, params } = ctx.kind(*lambda) else {
        return None;
    };
    let [p] = params.as_slice() else { return None };
    ctx.local(*input)?;
    (ctx.local(ctx.stripped(*body)) == Some(p.local)
        && ctx.types.exprs.get(id)? == ctx.types.exprs.get(*input)?)
    .then_some(*input)
}

fn test_path(path: &Path) -> bool {
    path.components()
        .any(|p| p.as_os_str() == "test" || p.as_os_str() == "tests")
        || path
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.starts_with("test_") || s.ends_with("_test"))
}

pub(super) fn collect(ctx: &Context<'_>, fns: &[Function<'_>], report: &mut Report) {
    let Some(plan) = &mut report.inputs.plan else {
        return;
    };
    plan.signatures = interface::signatures(ctx);
    let sources = &ctx.analysis.sources;
    for &m in ctx.trees.keys() {
        let file = &sources[ctx.analysis.files[m]];
        plan.sources
            .insert(file.path().to_owned(), file.text().to_owned());
    }
    let wanted = report
        .diagnostics
        .iter()
        .filter_map(|d| {
            let at = d.location.as_ref()?;
            Some((
                d.id,
                at.path.as_str(),
                at.start.as_ref()?.byte,
                at.end.as_ref()?.byte,
            ))
        })
        .collect::<HashSet<_>>();
    for f in fns
        .iter()
        .filter(|f| f.ordinary && !f.synthetic && !ctx.analysis.modules.is_test(f.at.module))
    {
        let file = &sources[ctx.analysis.files[f.at.module]];
        let path = file.path();
        let name = sources.display_path(path);
        let src = file.text();
        // The driver also inspects imports, tests and siblings. A narrower
        // CLI target must not grant write access to those other modules.
        if report
            .inputs
            .edit_scope
            .as_ref()
            .is_some_and(|scope| !path.starts_with(scope))
            || test_path(Path::new(&name))
            || report
                .inputs
                .base
                .file_name()
                .is_some_and(|n| n == "test" || n == "tests")
            || path.extension().is_none_or(|s| s != "emel")
            || ctx
                .walk(f.body, true)
                .any(|e| matches!(ctx.kind(e), E::Assert(_)))
        {
            continue;
        }
        let mut propose = |rule: Rule, span: Span, end: usize, replacement: String| {
            let start = usize::from(span.range.start());
            if span.module != f.at.module
                || !wanted.contains(&(
                    rule.describe().id,
                    name.as_str(),
                    start,
                    span.range.end().into(),
                ))
            {
                return;
            }
            let Some(original) = src.get(start..end) else {
                return;
            };
            // Leave all comments in place, including trailing explanations on the same line.
            let line = &src[src[..start].rfind('\n').map_or(0, |i| i + 1)
                ..src[end..].find('\n').map_or(src.len(), |i| end + i)];
            if line.contains('#') || original == replacement || replacement.is_empty() {
                return;
            }
            plan.edits.push(Edit {
                rule,
                path: path.to_owned(),
                start,
                end,
                replacement,
            });
        };
        if let Some((name, end, replacement)) = temporary(ctx, f, src) {
            propose(EL207, name, end, replacement);
        }
        for id in ctx.walk(f.body, false) {
            let (rule, inner) = if let Some(v) = logic::identity(ctx, id)
                && ctx.types.exprs.get(v) == Some(&Ty::Prim(Prim::Bool))
                && scalar(ctx, v)
            {
                (EL619, v)
            } else if let Some(v) = identity_map(ctx, id) {
                (EL309, v)
            } else {
                continue;
            };
            let span = ctx.expr_span(id);
            let sub = ctx.expr_span(inner);
            if sub.module != span.module || !span.range.contains_range(sub.range) {
                continue;
            }
            let Some(text) = src.get(std::ops::Range::from(sub.range)) else {
                continue;
            };
            let replacement = if matches!(ctx.kind(inner), E::Path(_) | E::Lit(_)) {
                text.to_owned()
            } else {
                format!("({text})")
            };
            propose(rule, span, span.range.end().into(), replacement);
        }
    }
}
