//! Intent-sensitive signs of incomplete edits. All names below are attached
//! to resolved bindings. A spelling alone never identifies a library call.
use super::{Context, data::Data, flow::Index, functions::Function};
use crate::{
    report::{Finding, Report},
    rule::Rule::*,
};
use emela_resolve::hir::{BinaryOp, ExprId, ExprKind as E, LocalId, Span};
use emela_syntax::ast::HasAttrs;
use emela_types::Ty;
use std::collections::HashMap;

pub(super) fn run(data: &Data<'_, '_>, fns: &[Function<'_>], report: &mut Report) {
    if !report.any(EL621, EL628) {
        return;
    }
    let ctx = data.ctx;
    let ix = data.ix;
    for f in fns.iter().filter(|f| f.ordinary && !f.synthetic) {
        let params = &f.item.sig.params;
        if report.selected(EL622)
            && params.len() >= 2
            && f.item.sig.type_params.is_empty()
            && !ctx.hir.defs[f.def].is_pub
            && !ix.values.contains(&f.def)
            && params
                .iter()
                .any(|param| !ix.uses_of(param.local).is_empty())
        {
            for p in params {
                let v = &ctx.hir.locals[p.local];
                if v.name.starts_with('_') || v.name.is_empty() || !ix.uses_of(p.local).is_empty() {
                    continue;
                }
                report.push(EL622, || {
                    Finding::lint(EL622, ctx.place(v.span))
                        .message(format!(
                            "The named parameter `{}` is not used, although other inputs contribute to this function.",
                            v.name
                        ))
                        .related("function", ctx.place(f.at))
                });
            }
        }
        if report.selected(EL625) {
            ordering(ctx, f, report);
        }
        if report.selected(EL627) {
            packaging(ctx, ix, f, report);
        }
        if report.selected(EL628) {
            siblings(ctx, f, report);
        }
        if report.selected(EL621) {
            for id in ctx.walk(f.body, false) {
                if let Some(target) = ctx.callee(id).and_then(|d| data.functions.get(&d))
                    && f.def != target.def
                    && target.ordinary
                {
                    misplaced(ctx, f, target, id, report);
                }
            }
        }
    }
}
fn misplaced(
    ctx: &Context<'_>,
    caller: &Function<'_>,
    target: &Function<'_>,
    id: ExprId,
    report: &mut Report,
) {
    let E::Call { args, .. } = ctx.kind(id) else {
        return;
    };
    let ps = &target.item.sig.params;
    if args.len() != ps.len()
        || args.len() < 2
        || args.len() > 32
        || args.iter().any(|a| a.label.is_some())
    {
        return;
    }
    let name = |v: LocalId| ctx.hir.locals[v].name.as_str();
    let Some(args) = ctx.args(id) else { return };
    let Ty::Fn(ty) = &caller.signature.ty else {
        return;
    };
    for (i, p) in ps.iter().enumerate() {
        let Some(v) = ctx.local(args[i]) else {
            continue;
        };
        let expected = name(p.local);
        if expected.len() < 2 || expected == name(v) || expected.starts_with('_') {
            continue;
        }
        let Some((slot, alt)) = caller
            .item
            .sig
            .params
            .iter()
            .enumerate()
            .find(|(_, p)| name(p.local) == expected)
        else {
            continue;
        };
        if ty.params.get(slot) != ctx.types.exprs.get(args[i]) {
            continue;
        }
        let Some(j) = ps.iter().position(|p| name(p.local) == name(v)) else {
            continue;
        };
        let actual = ctx.local(args[j]);
        if !(actual == Some(v) || actual == Some(alt.local))
            || ctx.types.exprs.get(args[i]) != ctx.types.exprs.get(args[j])
        {
            continue;
        }
        report.push(EL621, || {
            Finding::lint(EL621, ctx.place(ctx.expr_span(args[i])))
                .message(format!(
                    "Position {} expects `{expected}` but receives `{}`. Both names are available here.",
                    i + 1, name(v)
                ))
                .related("parameter", ctx.place(ctx.hir.locals[p.local].span))
                .related("other_argument", ctx.place(ctx.expr_span(args[j])))
                .related("matching_input", ctx.place(ctx.hir.locals[alt.local].span))
        });
        break;
    }
}
fn ordering(ctx: &Context<'_>, f: &Function<'_>, report: &mut Report) {
    let Some(decl) = &f.decl else { return };
    for comment in decl.doc_comments() {
        let order = comment
            .text()
            .trim_start_matches('#')
            .trim()
            .trim_end_matches(['.', '。'])
            .to_ascii_lowercase();
        let ascending = match order.as_str() {
            "sorts in ascending order"
            | "returns ascending order"
            | "昇順に並べる"
            | "昇順にソートする" => true,
            "sorts in descending order"
            | "returns descending order"
            | "降順に並べる"
            | "降順にソートする" => false,
            _ => continue,
        };
        let Some(e) = ctx.sole_expr(f.body) else {
            return;
        };
        for module in [&["List"][..], &["Std", "Array"][..]] {
            let op = |id, name| ctx.callee(id).is_some_and(|d| ctx.builtin(d, module, name));
            let sorted = if ascending && op(e, "reverse") {
                ctx.args(e)
                    .is_some_and(|a| a.first().is_some_and(|&v| op(v, "sort")))
            } else {
                !ascending && op(e, "sort")
            };
            if sorted {
                report.push(EL625, || {
                    Finding::lint(EL625, ctx.place(ctx.expr_span(e))).related(
                        "documented_order",
                        ctx.place(Span {
                            module: f.at.module,
                            range: comment.text_range(),
                        }),
                    )
                });
                return;
            }
        }
    }
}
fn packaging(ctx: &Context<'_>, ix: &Index, f: &Function<'_>, report: &mut Report) {
    if ctx.hir.defs[f.def].is_pub
        || ix.values.contains(&f.def)
        || !f.item.sig.type_params.is_empty()
    {
        return;
    }
    let Some([call]) = ix.calls.get(&f.def).map(Vec::as_slice) else {
        return;
    };
    let Some(e) = ctx.sole_expr(f.body) else {
        return;
    };
    let E::Tuple(parts) = ctx.kind(e) else { return };
    if parts.len() < 2
        || parts.len() != f.item.sig.params.len()
        || !parts
            .iter()
            .zip(&f.item.sig.params)
            .all(|(&part, p)| ctx.local(part) == Some(p.local))
    {
        return;
    }
    if ix.unpacked.contains(call) {
        report.push(EL627, || {
            Finding::lint(EL627, ctx.place(f.at))
                .related("immediate_unpack", ctx.place(ctx.expr_span(*call)))
        });
    }
}

fn numbered(s: &str) -> Option<(&str, &str)> {
    let prefix = s.trim_end_matches(|c: char| c.is_ascii_digit());
    (!prefix.is_empty() && prefix.len() != s.len()).then_some((prefix, &s[prefix.len()..]))
}
// Compare a family such as x1*y1, x2*y2, x3*y3, x4*y3. Require an
// available y4 and several independent examples of the same mapping.
fn siblings(ctx: &Context<'_>, f: &Function<'_>, report: &mut Report) {
    if f.item.sig.params.len() < 6 {
        return;
    }
    let params: HashMap<_, _> = f
        .item
        .sig
        .params
        .iter()
        .map(|p| (ctx.hir.locals[p.local].name.as_str(), p.local))
        .collect();
    let mut rows = HashMap::<(BinaryOp, &str, &str), Vec<_>>::new();
    for id in ctx.walk(f.body, false) {
        let E::Binary { op, lhs, rhs } = *ctx.kind(id) else {
            continue;
        };
        if !matches!(
            op,
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div
        ) {
            continue;
        }
        let (Some(a), Some(b)) = (ctx.local(lhs), ctx.local(rhs)) else {
            continue;
        };
        let left = ctx.hir.locals[a].name.as_str();
        let right = ctx.hir.locals[b].name.as_str();
        if params.get(left) != Some(&a) || params.get(right) != Some(&b) {
            continue;
        }
        if let (Some((x, i)), Some((y, j))) = (numbered(left), numbered(right))
            && x != y
        {
            rows.entry((op, x, y)).or_default().push((i, j, id, rhs));
        }
    }
    for ((_, _, right), items) in rows {
        let ok: HashMap<_, _> = items
            .iter()
            .filter(|t| t.0 == t.1)
            .map(|t| (t.0, t.2))
            .collect();
        if ok.len() < 3 {
            continue;
        }
        let mut wrong = items.iter().filter(|t| t.0 != t.1);
        if let Some(&(i, _, _, rhs)) = wrong.next()
            && wrong.next().is_none()
            && !ok.contains_key(i)
            && let Some(v) = params.get(format!("{right}{i}").as_str())
            && let Some(first) = items.iter().find(|t| t.0 == t.1)
        {
            report.push(EL628, || {
                Finding::lint(EL628, ctx.place(ctx.expr_span(rhs)))
                    .related("matching_pattern", ctx.place(ctx.expr_span(first.2)))
                    .related("other_input", ctx.place(ctx.hir.locals[*v].span))
            });
        }
    }
}
