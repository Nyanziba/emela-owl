//! Evidence for specific compatibility warnings. Compare the checked shapes
//! themselves, never parse the broader EL507 fingerprint or source text.
use super::{Keys, symbol};
use emela_resolve::hir::{DefId, Fields, Item, Res, Span};
use emela_types::{InitParams, Row, RowElem, Ty};
use std::collections::{BTreeMap, BTreeSet};

type Names = BTreeMap<String, String>;

#[derive(Default, PartialEq)]
pub(in crate::rules::diff) struct Contract {
    opaque: bool,
    arity: Option<usize>,
    provided: Names,
    required: Names,
    members: BTreeMap<String, Member>,
}

#[derive(Default, PartialEq)]
struct Member {
    // An added trait method with a default implementation is not required.
    required: bool,
    variant: bool,
    fields: BTreeSet<String>,
    labels: Vec<Option<String>>,
    args: Vec<Slot>,
    result: Option<Slot>,
    suspend: bool,
    fails: Names,
    uses: Names,
    bounds: Vec<Names>,
}

#[derive(PartialEq)]
struct Slot {
    key: String,
    concrete: Option<String>,
    function: Option<Box<FunctionType>>,
}

#[derive(PartialEq)]
struct FunctionType {
    shape: String,
    uses: Names,
    fails: Names,
}

fn ground(t: &Ty) -> bool {
    match t {
        Ty::Prim(_) | Ty::Never => true,
        Ty::Named(_, ts) | Ty::Tuple(ts) => ts.iter().all(ground),
        Ty::List(t) => ground(t),
        // Open effect rows, deeper nesting and generic substitutions stay
        // with the broader EL507. A callback is handled separately below.
        _ => false,
    }
}

impl Keys<'_> {
    fn slot(&self, t: &Ty) -> Slot {
        let function = if let Ty::Fn(f) = t
            && f.params.iter().all(ground)
            && ground(&f.ret)
            && f.uses
                .elems()
                .iter()
                .chain(f.fails.elems())
                .all(|elem| match elem {
                    RowElem::Tag(t) => t.args.iter().all(ground),
                    RowElem::Of(t) => ground(t),
                    _ => false,
                }) {
            Some(Box::new(FunctionType {
                shape: format!("({})->{}", self.types(&f.params), self.ty(&f.ret)),
                uses: self.concrete_row(&f.uses),
                fails: self.concrete_row(&f.fails),
            }))
        } else {
            None
        };
        Slot {
            key: self.ty(t),
            concrete: ground(t).then(|| t.display(&self.0.types.ty_table.cons).to_string()),
            function,
        }
    }

    fn names(&self, items: &[(Res, Span)]) -> Names {
        items
            .iter()
            .filter_map(|(r, _)| match r {
                Res::Def(d) => Some((symbol(self.0, *d), self.0.hir.defs[*d].name.to_string())),
                _ => None,
            })
            .collect()
    }

    fn concrete_row(&self, row: &Row) -> Names {
        row.elems()
            .iter()
            .filter_map(|e| {
                let name = match e {
                    RowElem::Tag(t) if t.args.iter().all(ground) => {
                        return Some((self.tag(t), self.0.hir.defs[t.def].name.to_string()));
                    }
                    RowElem::Of(t) if ground(t) => self.slot(t),
                    _ => return None,
                };
                Some((name.key, name.concrete?))
            })
            .collect()
    }

    fn init_member(&self, init: Option<&InitParams>) -> Member {
        let mut m = Member::default();
        if let Some(p) = init {
            m.labels = p
                .labels
                .iter()
                .map(|s| s.as_ref().map(ToString::to_string))
                .collect();
            m.args = p.tys.iter().map(|t| self.slot(t)).collect();
        }
        m
    }

    fn callable(&self, def: DefId) -> Member {
        let ctx = self.0;
        let mut m = Member::default();
        match ctx.hir.item(def) {
            Some(Item::TraitFn(f) | Item::Fn(f)) => {
                m.suspend = f.sig.is_suspend;
                m.required =
                    matches!(ctx.hir.item(def), Some(Item::TraitFn(_))) && f.body.is_none();
            }
            Some(Item::Op(op)) => {
                m.suspend = op.sig.is_suspend;
                m.required = true;
            }
            Some(Item::Member(member)) => {
                m.suspend = member.sig.is_suspend;
                m.required = true;
            }
            Some(Item::Ctor(c)) => {
                m.variant = matches!(ctx.hir.item(c.owner), Some(Item::Enum(_)));
                m.fields = fields(&c.fields);
            }
            Some(Item::Error(e)) => m.fields = fields(&e.fields),
            _ => {}
        }
        let Some(sig) = ctx.types.sigs.get(def) else {
            return m;
        };
        m.labels = sig
            .labels
            .iter()
            .map(|s| s.as_ref().map(ToString::to_string))
            .collect();
        for param in &sig.scheme.params {
            let mut constraints: Names = param
                .traits
                .iter()
                .map(|&d| (symbol(ctx, d), ctx.hir.defs[d].name.to_string()))
                .collect();
            for bound in &param.bounds {
                if !constraints.values().any(|name| name == bound.as_str()) {
                    constraints.insert(bound.to_string(), bound.to_string());
                }
            }
            m.bounds.push(constraints);
        }
        match &sig.scheme.ty {
            Ty::Fn(f) => {
                m.args = f.params.iter().map(|t| self.slot(t)).collect();
                m.result = Some(self.slot(&f.ret));
                m.fails = self.concrete_row(&f.fails);
                m.uses = self.concrete_row(&f.uses);
            }
            t => m.result = Some(self.slot(t)),
        }
        m
    }

    pub(super) fn contract(&self, def: DefId) -> Contract {
        let ctx = self.0;
        let sigs = &ctx.types.sigs;
        let mut c = Contract {
            opaque: ctx.hir.defs[def].is_opaque,
            ..Contract::default()
        };
        let named = |d: DefId| {
            let data = &ctx.hir.defs[d];
            (
                format!("{} {}", data.kind.describe(), data.name),
                self.callable(d),
            )
        };
        match ctx.hir.item(def) {
            Some(Item::Type(t)) => {
                c.arity = Some(t.type_params.len());
                c.provided = self.names(&t.derives);
                if let Some(ctor) = t.ctor.filter(|_| !c.opaque) {
                    let mut member = self.callable(ctor);
                    member.fields = fields(&t.fields);
                    c.members.insert("constructor".into(), member);
                }
            }
            Some(Item::Enum(t)) => {
                c.arity = Some(t.type_params.len());
                c.provided = self.names(&t.derives);
                if !c.opaque {
                    c.members.extend(t.variants.iter().copied().map(named));
                }
            }
            Some(Item::Trait(t)) => {
                c.required = self.names(&t.supertraits);
                c.members.extend(t.fns.iter().copied().map(named));
            }
            Some(Item::Effect(t)) => {
                c.arity = Some(t.type_params.len());
                c.members
                    .extend(t.ops.iter().chain(&t.members).copied().map(named));
            }
            Some(Item::Handler(_)) => {
                c.provided = sigs
                    .handler_effects(def)
                    .iter()
                    .map(|tag| (self.tag(tag), ctx.hir.defs[tag.def].name.to_string()))
                    .collect();
                c.members.insert(
                    "initializer".into(),
                    self.init_member(sigs.init_params(def)),
                );
            }
            Some(Item::Layer(_)) => {
                c.members.insert(
                    "initializer".into(),
                    self.init_member(sigs.layer_params(def)),
                );
            }
            item => {
                if let Some(Item::Error(e)) = item {
                    c.provided = self.names(&e.derives);
                }
                c.members.insert(String::new(), self.callable(def));
            }
        }
        c
    }
}

fn fields(f: &Fields) -> BTreeSet<String> {
    match f {
        Fields::Named(fs) => fs.iter().map(|f| f.name.to_string()).collect(),
        _ => BTreeSet::new(),
    }
}

fn extra<'a>(a: &'a Names, b: &'a Names) -> impl Iterator<Item = &'a str> {
    a.iter()
        .filter(|(k, _)| !b.contains_key(*k))
        .map(|(_, name)| name.as_str())
}

fn type_change(old: &Slot, new: &Slot, part: &str, parameter: bool) -> Option<String> {
    if old.key == new.key {
        return None;
    }
    if let (Some(a), Some(b)) = (&old.function, &new.function) {
        if a.shape != b.shape {
            return Some(format!("{part} has a different function type"));
        }
        // A callback parameter narrows when it permits *fewer* effects.
        // A returned function is the opposite: its caller must handle more.
        let (larger, smaller) = if parameter { (a, b) } else { (b, a) };
        for (kind, left, right) in [
            ("effect", &larger.uses, &smaller.uses),
            ("failure", &larger.fails, &smaller.fails),
        ] {
            if let Some(name) = extra(left, right).next() {
                return Some(if parameter {
                    format!("{part} no longer accepts a callback with {kind} {name}")
                } else {
                    format!("{part} now returns a function with {kind} {name}")
                });
            }
        }
        return None;
    }
    let (a, b) = (old.concrete.as_ref()?, new.concrete.as_ref()?);
    Some(if a == b {
        format!("{part} now refers to a different definition of {a}")
    } else {
        format!("{part} changed from {a} to {b}")
    })
}

impl Member {
    fn changes(
        &self,
        now: &Self,
        removed: &mut Vec<String>,
        changed: &mut Vec<String>,
        name: &str,
    ) {
        let prefix = if name.is_empty() {
            String::new()
        } else {
            format!("{name} ")
        };
        for field in self.fields.difference(&now.fields) {
            removed.push(format!("{prefix}field '{field}' is no longer exposed"));
        }
        if !self.required && now.required {
            changed.push(format!("{prefix}now requires an implementation"));
        }
        if self.args.len() != now.args.len() {
            changed.push(format!(
                "{prefix}arity changed from {} to {}",
                self.args.len(),
                now.args.len()
            ));
        }
        for label in self.labels.iter().flatten() {
            if !self.fields.contains(label) && !now.labels.iter().flatten().any(|v| v == label) {
                changed.push(format!(
                    "{prefix}argument label '{label}' is no longer accepted"
                ));
            }
        }
        for (i, (a, b)) in self.args.iter().zip(&now.args).enumerate() {
            if let Some(reason) = type_change(a, b, &format!("{prefix}argument {}", i + 1), true) {
                changed.push(reason);
            }
        }
        if let (Some(a), Some(b)) = (&self.result, &now.result)
            && let Some(reason) = type_change(a, b, &format!("{prefix}result type"), false)
        {
            changed.push(reason);
        }
        if !self.suspend && now.suspend {
            changed.push(format!("{prefix}may now suspend"));
        }
        for name in extra(&now.fails, &self.fails) {
            changed.push(format!("{prefix}can now fail with {name}"));
        }
        for name in extra(&now.uses, &self.uses) {
            changed.push(format!("{prefix}now requires effect {name}"));
        }
        if self.bounds.len() == now.bounds.len() {
            for (i, (a, b)) in self.bounds.iter().zip(&now.bounds).enumerate() {
                for bound in extra(b, a) {
                    changed.push(format!(
                        "{prefix}type parameter {} now requires {bound}",
                        i + 1
                    ));
                }
            }
        }
    }
}

impl Contract {
    pub(in crate::rules::diff) fn changes(&self, now: &Self) -> (Vec<String>, Vec<String>) {
        let (mut removed, mut changed) = (Vec::new(), Vec::new());
        if !self.opaque && now.opaque {
            removed.push("the type is now opaque".into());
        }
        for name in extra(&self.provided, &now.provided) {
            removed.push(format!("no longer provides {name}"));
        }
        for name in extra(&now.required, &self.required) {
            changed.push(format!("now requires {name}"));
        }
        if let (Some(a), Some(b)) = (self.arity, now.arity)
            && a != b
        {
            changed.push(format!("type parameter count changed from {a} to {b}"));
        }
        for (name, member) in &self.members {
            match now.members.get(name) {
                Some(next) => member.changes(next, &mut removed, &mut changed, name),
                None if !now.opaque => removed.push(format!("{name} is no longer available")),
                _ => {}
            }
        }
        for (name, member) in &now.members {
            if !self.members.contains_key(name) && !self.opaque {
                if member.variant {
                    changed.push(format!(
                        "added {name}, which may invalidate exhaustive matches"
                    ));
                } else if member.required {
                    changed.push(format!("added required {name}"));
                }
            }
        }
        (removed, changed)
    }
}
