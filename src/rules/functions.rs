//! Project-wide function checks. Traverse modules in displayed path order so
//! every repeated body points at the same first definition on every run.
use std::collections::{HashMap, HashSet};

use emela_resolve::hir::{BinaryOp, DefId, ExprId, ExprKind, FnItem, Item, Res, Span};
use emela_syntax::{
    SyntaxKind,
    ast::{AstNode, FnDecl, HasAttrs},
};
use emela_types::Scheme;

use super::Context;
use crate::report::{Finding, Report};
use crate::rule::Rule::{EL104, EL205};

pub(super) struct Function<'a> {
    pub def: DefId,
    pub at: Span,
    pub item: &'a FnItem,
    pub body: ExprId,
    pub signature: &'a Scheme,
    pub synthetic: bool,
    pub ordinary: bool,
    pub decl: Option<FnDecl>,
}

pub(super) fn collect<'a>(ctx: &'a Context<'a>) -> Vec<Function<'a>> {
    let mut fns = Vec::new();
    let mut modules: Vec<_> = ctx.trees.keys().copied().collect();
    modules.sort_by_cached_key(|&m| {
        ctx.analysis
            .sources
            .display_path(ctx.analysis.sources[ctx.analysis.files[m]].path())
    });
    for module in modules {
        let Some(items) = ctx.hir.modules.get(module) else {
            continue;
        };
        let declarations: HashMap<_, _> = ctx.trees[&module]
            .children()
            .filter_map(FnDecl::cast)
            .filter_map(|f| Some((f.name()?.text_range(), f)))
            .collect();
        for &def in &items.items {
            let data = &ctx.hir.defs[def];
            let (Some(Item::Fn(item)), Some(at), Some(sig)) =
                (ctx.hir.item(def), data.span, ctx.types.sigs.get(def))
            else {
                continue;
            };
            let (Some(body), Some(decl)) = (item.body, declarations.get(&at.range)) else {
                continue;
            };
            let ordinary = data.name != "main"
                && !ctx.tests.contains(&def)
                && !item.is_external
                && !item.is_intrinsic
                && item.exports.is_empty()
                && item.entries.is_empty()
                && decl.annotations().next().is_none();
            // Some syntax creates implicit calls or bindings, or disappears in the HIR.
            let synthetic = decl.syntax().descendants().any(|n| match n.kind() {
                SyntaxKind::EFFECT_ALIAS => true,
                #[cfg(not(feature = "emela-0-29"))]
                SyntaxKind::FOR_EXPR
                | SyntaxKind::ENSURE_STMT
                | SyntaxKind::MARKUP_ELEMENT
                | SyntaxKind::MARKUP_FRAGMENT => true,
                _ => false,
            });
            fns.push(Function {
                def,
                at,
                item,
                body,
                signature: &sig.scheme,
                synthetic,
                ordinary,
                decl: Some(decl.clone()),
            });
        }
    }
    fns
}

/// An adapter can give a function value a distinct role (callback, witness,
/// etc.). Exclude any candidate used outside a callee position.
pub(super) fn used_as_values(ctx: &Context<'_>) -> HashSet<DefId> {
    let mut callees = HashSet::new();
    let mut refs = Vec::new();
    for (id, expr) in ctx.hir.exprs.iter() {
        if !ctx.trees.contains_key(&expr.span.module) {
            continue;
        }
        match &expr.kind {
            ExprKind::Call { callee, .. } => {
                callees.insert(*callee);
            }
            ExprKind::Binary {
                op: BinaryOp::Pipe,
                rhs,
                ..
            } => {
                callees.insert(*rhs);
            }
            ExprKind::Path(Res::Def(def)) => refs.push((id, *def)),
            _ => {}
        }
    }
    refs.into_iter()
        .filter_map(|(id, def)| (!callees.contains(&id)).then_some(def))
        .collect()
}

pub(super) fn wrappers(
    ctx: &Context<'_>,
    functions: &[Function<'_>],
    values: &HashSet<DefId>,
    report: &mut Report,
) {
    let eligible: HashMap<_, _> = functions
        .iter()
        .filter(|f| f.ordinary)
        .map(|f| (f.def, f))
        .collect();
    let mut edges = HashMap::new();
    for f in functions {
        if !f.ordinary
            || f.synthetic
            || ctx.hir.defs[f.def].is_pub
            || values.contains(&f.def)
            || f.item.sig.params.is_empty()
        {
            continue;
        }
        let Some(target) = forwarded_call(ctx, f).and_then(|def| eligible.get(&def)) else {
            continue;
        };
        if f.def == target.def
            || f.signature != target.signature
            || f.item.sig.is_suspend != target.item.sig.is_suspend
        {
            continue;
        }
        edges.insert(f.def, target.def);
    }
    let cycles = cycles(&edges);
    edges.retain(|f, target| !cycles.contains(f) && !cycles.contains(target));
    let targets: HashSet<_> = edges.values().copied().collect();
    for (&def, &target) in &edges {
        if report.selected(EL205) && (targets.contains(&def) || edges.contains_key(&target)) {
            if !targets.contains(&def)
                && let Some(&next) = edges.get(&target)
            {
                report.push(EL205, || {
                    Finding::lint(EL205, ctx.place(eligible[&def].at))
                        .related("forwarder", ctx.place(eligible[&target].at))
                        .related("next_delegate", ctx.place(eligible[&next].at))
                });
            }
            continue;
        }
        report.push(EL104, || {
            Finding::lint(EL104, ctx.place(eligible[&def].at))
                .message(format!(
                    "Private function `{}` only forwards its parameters in order to `{}`.",
                    ctx.hir.defs[def].name, ctx.hir.defs[target].name
                ))
                .related("delegate", ctx.place(eligible[&target].at))
        });
    }
}

// One outgoing edge per candidate. Following each edge once avoids quadratic
// work on a long chain and keeps mutually recursive functions out of EL104.
fn cycles(edges: &HashMap<DefId, DefId>) -> HashSet<DefId> {
    let mut seen = HashSet::new();
    let mut cyclic = HashSet::new();
    for &start in edges.keys() {
        let mut path = Vec::new();
        let mut node = start;
        while let Some(&next) = edges.get(&node) {
            if !seen.insert(node) {
                if let Some(begin) = path.iter().position(|&id| id == node) {
                    cyclic.extend(&path[begin..]);
                }
                break;
            }
            path.push(node);
            node = next;
        }
    }
    cyclic
}

fn forwarded_call(ctx: &Context<'_>, f: &Function<'_>) -> Option<DefId> {
    let call = ctx.sole_expr(f.body)?;
    let (head, piped) = match ctx.kind(call) {
        ExprKind::Binary {
            op: BinaryOp::Pipe,
            lhs,
            rhs,
        } => (*rhs, Some(*lhs)),
        ExprKind::Call { .. } => (call, None),
        _ => return None,
    };
    let (callee, args) = match ctx.kind(head) {
        ExprKind::Call { callee, args } => (*callee, args.as_slice()),
        _ if piped.is_some() => (head, &[][..]),
        _ => return None,
    };
    let (target, receiver) = match ctx.kind(callee) {
        ExprKind::Path(Res::Def(def)) => (*def, None),
        ExprKind::Field { base, .. } => (*ctx.types.methods.get(callee)?, Some(*base)),
        _ => return None,
    };
    let slots = ctx.types.calls.get(call)?;
    let params = &f.item.sig.params;
    // Verify both source order and the order after resolving named arguments.
    let written = piped
        .into_iter()
        .chain(receiver)
        .chain(args.iter().map(|a| a.value));
    if slots.len() != params.len() || !written.map(Some).eq(slots.iter().copied()) {
        return None;
    }
    for (argument, param) in slots.iter().zip(params) {
        if !matches!(ctx.kind((*argument)?), ExprKind::Path(Res::Local(v)) if *v == param.local) {
            return None;
        }
    }
    Some(target)
}
