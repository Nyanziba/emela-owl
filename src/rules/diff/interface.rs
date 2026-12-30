//! Stable symbol and signature keys. No arena index, source offset, or
//! allocation order of one type checker may be compared to the other.
mod contract;

use super::Context;
use crate::report::Place;
use emela_resolve::hir::{DefId, DefModule, Item, Res, Span};
use emela_types::{InitParams, Row, RowElem, Tag, Ty};
use std::collections::BTreeMap;

pub(super) struct Export {
    pub at: Place,
    pub signature: String,
    pub name: String,
    pub module: String,
    pub contract: contract::Contract,
}

pub(super) fn symbol(ctx: &Context<'_>, def: DefId) -> String {
    let d = &ctx.hir.defs[def];
    let scope = match &d.module {
        DefModule::Source(m) => {
            let module = &ctx.hir.modules[*m];
            if let Some(package) = ctx.analysis.modules.package_of(*m) {
                format!("dep:{}:{:?}", package.name, module.name.segments().get(1..))
            } else if module.is_core {
                format!("core:{}", module.name)
            } else {
                format!("project:{}", module.name)
            }
        }
        DefModule::Builtin(m) => format!("builtin:{m}"),
        DefModule::Prelude => "prelude".to_owned(),
    };
    let parent = d
        .parent
        .map(|p| ctx.hir.defs[p].name.as_str())
        .unwrap_or_default();
    format!("{scope}:{parent}:{:?}:{}", d.kind, d.name)
}

fn sorted(items: impl Iterator<Item = String>) -> String {
    let mut items: Vec<_> = items.collect();
    items.sort();
    items.join(",")
}

struct Keys<'a>(&'a Context<'a>);

impl Keys<'_> {
    fn tag(&self, t: &Tag) -> String {
        format!("{}[{}]", symbol(self.0, t.def), self.types(&t.args))
    }

    fn row(&self, r: &Row) -> String {
        sorted(r.elems().iter().map(|elem| match elem {
            RowElem::Tag(t) => self.tag(t),
            RowElem::Bound(n) => format!("param{n}"),
            RowElem::Of(t) => format!("of({})", self.ty(t)),
            RowElem::Cap(c) => format!("cap({})", self.tag(&c.tag)),
            RowElem::Var(_) => "?".to_owned(),
        }))
    }

    fn types(&self, ts: &[Ty]) -> String {
        ts.iter().map(|t| self.ty(t)).collect::<Vec<_>>().join(",")
    }

    fn ty(&self, t: &Ty) -> String {
        match t {
            Ty::Prim(p) => format!("{p:?}"),
            Ty::Never => "!".to_owned(),
            Ty::Var(_) | Ty::Error => "?".to_owned(),
            Ty::Bound(i) => format!("param{i}"),
            Ty::Tuple(ts) => format!("({})", self.types(ts)),
            Ty::List(elem) => format!("[{}]", self.ty(elem)),
            Ty::Named(con, args) => format!(
                "{}[{}]",
                symbol(self.0, self.0.types.ty_table.def(*con)),
                self.types(args)
            ),
            Ty::Fn(f) => format!(
                "fn({})->{} fails({}) uses({})",
                self.types(&f.params),
                self.ty(&f.ret),
                self.row(&f.fails),
                self.row(&f.uses)
            ),
            Ty::Set(kind, r) => format!("{kind:?}({})", self.row(r)),
            Ty::Cap(ts, _) => format!("use({})", sorted(ts.iter().map(|t| self.tag(t)))),
        }
    }

    fn constraints(&self, refs: &[(Res, Span)]) -> String {
        sorted(refs.iter().filter_map(|(r, _)| match r {
            Res::Def(d) => Some(symbol(self.0, *d)),
            _ => None,
        }))
    }

    fn signature(&self, def: DefId) -> String {
        let ctx = self.0;
        let Some(sig) = ctx.types.sigs.get(def) else {
            return String::new();
        };
        let params: Vec<_> = sig
            .scheme
            .params
            .iter()
            .map(|p| {
                let traits = sorted(p.traits.iter().map(|&d| symbol(ctx, d)));
                let bounds = sorted(p.bounds.iter().map(ToString::to_string));
                let caps = sorted(p.caps.iter().flatten().map(|t| self.tag(t)));
                format!("{:?}({traits}|{bounds}|{caps})", p.kind)
            })
            .collect();
        let suspend = match ctx.hir.item(def) {
            Some(Item::Fn(f) | Item::TraitFn(f)) => f.sig.is_suspend,
            Some(Item::Op(op)) => op.sig.is_suspend,
            _ => false,
        };
        format!(
            "{suspend}:{params:?}:{:?}:{}",
            sig.labels,
            self.ty(&sig.scheme.ty)
        )
    }

    fn member(&self, def: DefId) -> String {
        format!("{}={}", symbol(self.0, def), self.signature(def))
    }

    fn init(&self, params: Option<&InitParams>) -> String {
        params
            .map(|p| format!("{:?}({})", p.labels, self.types(&p.tys)))
            .unwrap_or_default()
    }

    fn interface(&self, def: DefId) -> Option<String> {
        let ctx = self.0;
        let sigs = &ctx.types.sigs;
        let opaque = ctx.hir.defs[def].is_opaque;
        Some(match ctx.hir.item(def)? {
            Item::Fn(_) | Item::Const(_) => self.signature(def),
            Item::Type(t) => {
                let ctor = t.ctor.filter(|_| !opaque).map(|c| self.signature(c));
                format!(
                    "type {} {opaque} {ctor:?} {}",
                    t.type_params.len(),
                    self.constraints(&t.derives)
                )
            }
            Item::Enum(t) => {
                let variants: Vec<_> = t
                    .variants
                    .iter()
                    .filter(|_| !opaque)
                    .map(|&c| self.member(c))
                    .collect();
                format!(
                    "enum {} {opaque} {variants:?} {:?} {}",
                    t.type_params.len(),
                    t.tags,
                    self.constraints(&t.derives)
                )
            }
            Item::Error(t) => format!("{} {}", self.signature(def), self.constraints(&t.derives)),
            Item::Trait(t) => format!(
                "{} {}",
                self.constraints(&t.supertraits),
                sorted(t.fns.iter().map(|&d| self.member(d)))
            ),
            Item::Effect(e) => {
                let base = sigs.label_base(def).map(|tag| self.tag(tag));
                let ops = sorted(e.ops.iter().chain(&e.members).map(|&d| self.member(d)));
                format!("{} {base:?} {ops}", e.type_params.len())
            }
            Item::Handler(_) => format!(
                "{} {}",
                self.init(sigs.init_params(def)),
                sorted(sigs.handler_effects(def).iter().map(|t| self.tag(t)))
            ),
            Item::Layer(_) => self.init(sigs.layer_params(def)),
            _ => return None,
        })
    }
}

pub(super) fn exports(ctx: &Context<'_>) -> BTreeMap<String, Export> {
    let mut map = BTreeMap::new();
    let keys = Keys(ctx);
    for &m in ctx.trees.keys() {
        let Some(module) = ctx.hir.modules.get(m) else {
            continue;
        };
        if ctx.analysis.modules.is_test(m) {
            continue;
        }
        for &def in &module.items {
            let data = &ctx.hir.defs[def];
            if !data.is_pub || data.parent.is_some() || ctx.tests.contains(&def) {
                continue;
            }
            if let (Some(at), Some(signature)) = (data.span, keys.interface(def)) {
                map.insert(
                    symbol(ctx, def),
                    Export {
                        at: ctx.place(at),
                        signature,
                        name: format!("{}.{}", module.name, data.name),
                        module: module.name.to_string(),
                        contract: keys.contract(def),
                    },
                );
            }
        }
    }
    map
}

// Compare every project function, including private helpers. Anonymous local
// functions live inside these declarations and are not edit targets.
pub(in crate::rules) fn signatures(ctx: &Context<'_>) -> Vec<String> {
    let keys = Keys(ctx);
    let mut signatures = Vec::new();
    for (def, data) in ctx.hir.defs.iter() {
        if let DefModule::Source(m) = data.module
            && ctx.trees.contains_key(&m)
            && ctx.types.sigs.get(def).is_some()
        {
            signatures.push(keys.member(def));
        }
    }
    signatures.sort();
    signatures
}
