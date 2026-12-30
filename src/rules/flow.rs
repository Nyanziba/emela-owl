//! Resolved references shared by the opt-in analyses. Only direct lexical
//! bindings are followed. A closure value is not an execution of its body.
use emela_resolve::hir::{
    BinaryOp, DefId, DefModule, ExprId, ExprKind, Literal, LocalId, PatKind, Res, Stmt, UnaryOp,
};
use emela_types::{Prim, Ty};
use std::collections::{HashMap, HashSet};

use super::{Context, checks, functions};

#[derive(Default)]
pub(super) struct Index {
    pub bindings: HashMap<LocalId, ExprId>,
    pub functions: HashMap<LocalId, ExprId>,
    pub uses: HashMap<LocalId, Vec<ExprId>>,
    pub receivers: HashMap<ExprId, ExprId>,
    pub calls: HashMap<DefId, Vec<ExprId>>,
    pub values: HashSet<DefId>,
    pub unpacked: HashSet<ExprId>,
}

impl Index {
    pub fn build(ctx: &Context<'_>) -> Self {
        let mut ix = Index {
            values: functions::used_as_values(ctx),
            ..Default::default()
        };
        for (id, e) in ctx.hir.exprs.iter() {
            if !ctx.trees.contains_key(&e.span.module) {
                continue;
            }
            match &e.kind {
                ExprKind::Block(b) => {
                    for s in &b.stmts {
                        if let Stmt::Let { pat, value, .. } = s
                            && matches!(ctx.hir.pats[*pat].kind, PatKind::Tuple(_))
                        {
                            ix.unpacked.insert(*value);
                        }
                        if let Stmt::LocalFn(f) = s {
                            ix.functions.insert(f.local, f.body);
                        } else if let Stmt::Let { pat, value, .. } = s
                            && let PatKind::Bind(v) = ctx.hir.pats[*pat].kind
                        {
                            ix.bindings.insert(v, *value);
                            if let ExprKind::Lambda { body, .. } = ctx.kind(*value) {
                                ix.functions.insert(v, *body);
                            }
                        }
                    }
                }
                ExprKind::Path(Res::Local(v)) => ix.uses.entry(*v).or_default().push(id),
                _ => {
                    if let Some(d) = ctx.callee(id) {
                        ix.calls.entry(d).or_default().push(id);
                        if let Some(head) = ctx.head(id)
                            && let ExprKind::Field { base, .. } = ctx.kind(head)
                        {
                            ix.receivers.insert(*base, id);
                        }
                    }
                }
            }
        }
        ix
    }

    pub fn uses_of(&self, v: LocalId) -> &[ExprId] {
        self.uses.get(&v).map_or(&[], Vec::as_slice)
    }

    /// Keep the last named binding when its value is a call or a calculation.
    /// A later read of that binding observes the same value, even when a
    /// second invocation of the original call might return something else.
    pub(super) fn alias(&self, ctx: &Context<'_>, id: ExprId) -> Option<LocalId> {
        let mut v = ctx.local(id)?;
        for _ in 0..64 {
            let Some(next) = self.bindings.get(&v).and_then(|e| ctx.local(*e)) else {
                return Some(v);
            };
            v = next;
        }
        None
    }

    /// Resolve only simple immutable assignments. The cap also bounds work
    /// on very long chains and keeps incomplete compiler data conservative.
    pub fn origin(&self, ctx: &Context<'_>, mut e: ExprId) -> Option<ExprId> {
        for _ in 0..64 {
            if let ExprKind::Path(Res::Local(v)) = ctx.kind(e)
                && let Some(&next) = self.bindings.get(v)
            {
                e = next;
            } else {
                return Some(e);
            }
        }
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Value {
    Integer(i128),
    Bool(bool),
    Text(String),
}

impl Context<'_> {
    pub(super) fn value(&self, id: ExprId) -> Option<Value> {
        if self.refers_to(id, self.yes) {
            return Some(Value::Bool(true));
        }
        if self.refers_to(id, self.no) {
            return Some(Value::Bool(false));
        }
        if let ExprKind::Lit(Literal::String(s)) = self.kind(id) {
            return Some(Value::Text(s.clone()));
        }
        checks::integer(self, id).map(Value::Integer)
    }

    pub(super) fn float_bits(&self, id: ExprId) -> Option<u64> {
        let (id, negative) = match self.kind(id) {
            ExprKind::Unary {
                op: UnaryOp::Neg,
                operand,
            } => (*operand, true),
            _ => (id, false),
        };
        let ExprKind::Lit(Literal::Float(t)) = self.kind(id) else {
            return None;
        };
        let n = t.parse::<f64>().ok()?;
        // Value comparison treats +0 and -0 as equal.
        Some(if negative && n != 0.0 { -n } else { n }.to_bits())
    }

    pub(super) fn constant_fallback(&self, id: ExprId) -> bool {
        self.value(id).is_some()
            || self.float_bits(id).is_some()
            || self.refers_to(id, self.hir.prelude_def("None"))
            || matches!(self.kind(id), ExprKind::List { elems, rest: None } if elems.is_empty())
    }

    pub(super) fn local(&self, id: ExprId) -> Option<LocalId> {
        if let ExprKind::Path(Res::Local(v)) = self.kind(id) {
            Some(*v)
        } else {
            None
        }
    }

    pub(super) fn primitive_eq(&self, id: ExprId) -> bool {
        matches!(self.types.exprs.get(id), Some(Ty::Prim(p))
            if p.is_integer() || matches!(p, Prim::String | Prim::Bool))
    }

    pub(super) fn builtin(&self, def: DefId, module: &[&str], name: &str) -> bool {
        let data = &self.hir.defs[def];
        data.name == name
            && match &data.module {
                DefModule::Source(m) => self
                    .hir
                    .modules
                    .get(*m)
                    .is_some_and(|s| s.is_core && s.name.segments() == module),
                DefModule::Builtin(m) => module == [m.as_str()],
                _ => false,
            }
    }

    pub(super) fn head(&self, id: ExprId) -> Option<ExprId> {
        self.types.calls.get(id)?;
        match self.kind(id) {
            ExprKind::Call { callee, .. } => Some(*callee),
            ExprKind::Binary {
                op: BinaryOp::Pipe,
                rhs,
                ..
            } => Some(match self.kind(*rhs) {
                ExprKind::Call { callee, .. } => *callee,
                _ => *rhs,
            }),
            _ => None,
        }
    }

    pub(super) fn resolved(&self, id: ExprId) -> Option<DefId> {
        match self.kind(id) {
            ExprKind::Path(Res::Def(d)) => Some(*d),
            ExprKind::Field { .. } => self
                .types
                .methods
                .get(id)
                .or_else(|| self.types.ops.get(id))
                .copied(),
            _ => None,
        }
    }

    pub(super) fn callee(&self, id: ExprId) -> Option<DefId> {
        self.resolved(self.head(id)?)
    }

    pub(super) fn args(&self, id: ExprId) -> Option<Vec<ExprId>> {
        self.types.calls.get(id)?.iter().copied().collect()
    }

    pub(super) fn pure(&self, id: ExprId) -> bool {
        self.types.errors.get(id).is_some_and(|r| r.is_empty())
            && self.types.effects.get(id).is_some_and(|r| r.is_empty())
    }

    pub(super) fn real_match(&self, id: ExprId) -> bool {
        let span = self.expr_span(id);
        self.trees[&span.module].covering_element(span.range).kind()
            == emela_syntax::SyntaxKind::MATCH_EXPR
    }

    pub(super) fn stripped(&self, id: ExprId) -> ExprId {
        self.sole_expr(id).unwrap_or(id)
    }

    pub(super) fn children_now(&self, id: ExprId) -> Vec<ExprId> {
        match self.kind(id) {
            ExprKind::Block(b) => b.stmts.iter().filter_map(statement).chain(b.tail).collect(),
            ExprKind::Lambda { .. } => Vec::new(),
            _ => self.hir.child_exprs(id),
        }
    }

    pub(super) fn walk(
        &self,
        root: ExprId,
        include_nested: bool,
    ) -> impl Iterator<Item = ExprId> + '_ {
        let mut pending = vec![root];
        std::iter::from_fn(move || {
            let id = pending.pop()?;
            let children = if include_nested {
                self.hir.child_exprs(id)
            } else {
                self.children_now(id)
            };
            pending.extend(children.into_iter().rev());
            Some(id)
        })
    }
}

pub(super) fn statement(stmt: &Stmt) -> Option<ExprId> {
    match stmt {
        Stmt::Let { value, .. } | Stmt::Expr(value) => Some(*value),
        Stmt::LocalFn(_) => None,
    }
}
