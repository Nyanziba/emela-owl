//! Save only cross-module consumers with their original byte ranges. A local
//! or unchanged nested call still participates in error attribution.
use super::{Client, Context};
use crate::rules::diff::interface::symbol;
use emela_resolve::{
    ModuleId,
    hir::{DefId, DefModule, ExprKind, PatKind, RefTarget, Res, Span, TypeKind},
};
use emela_types::Ty;
use line_index::TextRange;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Reference,
    Match,
}

pub(super) struct Reference {
    kind: Kind,
    pub range: TextRange,
    pub key: Option<String>,
}

impl Client {
    pub(super) fn innermost(&self, range: TextRange, code: &str) -> Option<&Reference> {
        // Only an exhaustiveness diagnostic can use a whole match as
        // evidence. An error in one arm need not concern the matched enum.
        let kind = if code == "E3102" {
            Kind::Match
        } else {
            Kind::Reference
        };
        let mut found: Option<&Reference> = None;
        let mut ambiguous = false;
        for r in &self.refs {
            if r.kind != kind || !r.range.contains_range(range) {
                continue;
            }
            match found {
                Some(prev) if prev.range.len() < r.range.len() => continue,
                Some(prev) if prev.range.len() == r.range.len() => {
                    ambiguous |= prev.key != r.key;
                }
                _ => {
                    found = Some(r);
                    ambiguous = false;
                }
            }
        }
        found.filter(|_| !ambiguous)
    }
}

fn target(ctx: &Context<'_>, from: ModuleId, id: DefId) -> Option<String> {
    let data = &ctx.hir.defs[id];
    let DefModule::Source(to) = data.module else {
        return None;
    };
    if from == to || !ctx.trees.contains_key(&to) || ctx.analysis.modules.is_test(to) {
        return None;
    }
    // A constructor, trait method or operation changes its owning export.
    let def = data.parent.unwrap_or(id);
    ctx.hir.defs[def].is_pub.then(|| symbol(ctx, def))
}

pub(in crate::rules::diff) fn clients(ctx: &Context<'_>) -> BTreeMap<String, Client> {
    let mut by_module: HashMap<ModuleId, Vec<Reference>> = HashMap::new();
    let mut add = |span: Span, key: Option<String>, kind| {
        if ctx.trees.contains_key(&span.module) && !span.range.is_empty() {
            by_module.entry(span.module).or_default().push(Reference {
                kind,
                range: span.range,
                key,
            });
        }
    };
    for r in &ctx.hir.refs {
        if !ctx.trees.contains_key(&r.span.module) {
            continue;
        }
        let key = match r.target {
            RefTarget::Def(d) => target(ctx, r.span.module, d),
            RefTarget::Module(m) if m != r.span.module && ctx.trees.contains_key(&m) => ctx
                .hir
                .modules
                .get(m)
                .map(|module| format!("module:{}", module.name)),
            _ => continue,
        };
        add(r.span, key, Kind::Reference);
    }
    for (id, expr) in ctx.hir.exprs.iter() {
        let span = expr.span;
        if !ctx.trees.contains_key(&span.module) {
            continue;
        }
        let named = |id| match ctx.types.exprs.get(id) {
            Some(Ty::Named(con, _)) => Some(ctx.types.ty_table.def(*con)),
            _ => None,
        };
        let resolve = |id| {
            ctx.resolved(id)
                .or_else(|| ctx.types.members.get(id).copied())
        };
        let (def, kind) = match &expr.kind {
            ExprKind::Match { scrutinee, .. } => (named(*scrutinee), Kind::Match),
            ExprKind::Field { base, .. } if ctx.types.fields.get(id).is_some() => {
                (named(*base), Kind::Reference)
            }
            _ if ctx.head(id).is_some() => (ctx.head(id).and_then(resolve), Kind::Reference),
            ExprKind::Path(Res::Def(_)) | ExprKind::Field { .. } => (resolve(id), Kind::Reference),
            _ => continue,
        };
        add(span, def.and_then(|d| target(ctx, span.module, d)), kind);
    }
    for (_, p) in ctx.hir.pats.iter() {
        if let PatKind::Ctor {
            res: Res::Def(d), ..
        }
        | PatKind::Const(Res::Def(d)) = p.kind
            && ctx.trees.contains_key(&p.span.module)
        {
            add(p.span, target(ctx, p.span.module, d), Kind::Reference);
        }
    }
    for (_, t) in ctx.hir.types.iter() {
        if let Some(span) = t.span
            && ctx.trees.contains_key(&span.module)
            && let TypeKind::Path {
                res: Res::Def(d), ..
            } = t.kind
        {
            add(span, target(ctx, span.module, d), Kind::Reference);
        }
    }
    let sources = &ctx.analysis.sources;
    by_module
        .into_iter()
        .filter(|(_, refs)| refs.iter().any(|r| r.key.is_some()))
        .map(|(m, refs)| {
            let file = &sources[ctx.analysis.files[m]];
            (
                sources.display_path(file.path()),
                Client {
                    source: file.text().to_owned(),
                    refs,
                },
            )
        })
        .collect()
}
