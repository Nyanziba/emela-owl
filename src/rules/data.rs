//! Argument-to-result and argument-to-assertion summaries for direct calls.
//! Unknown code (including recursion) never proves that input was ignored.
use super::{Context, flow::Index, functions::Function};
use emela_resolve::hir::{DefId, ExprId, ExprKind as E, LocalId, PatKind, Res, Stmt};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Default)]
pub(super) struct Influence {
    pub result: u128,
    pub verified: u128,
    pub checks: bool,
}
impl Influence {
    fn merge_checks(&mut self, other: Self) {
        self.verified |= other.verified;
        self.checks |= other.checks;
    }
}

pub(super) struct Data<'a, 's> {
    pub ctx: &'a Context<'s>,
    pub ix: &'a Index,
    pub functions: HashMap<DefId, &'a Function<'s>>,
    cache: HashMap<DefId, Option<Influence>>,
    pending: HashSet<DefId>,
    pub limited: usize,
}

impl<'a, 's> Data<'a, 's> {
    pub fn new(ctx: &'a Context<'s>, ix: &'a Index, fns: &'a [Function<'s>]) -> Self {
        Self {
            ctx,
            ix,
            functions: fns.iter().map(|f| (f.def, f)).collect(),
            cache: HashMap::new(),
            pending: HashSet::new(),
            limited: 0,
        }
    }

    pub fn summarize(&mut self, def: DefId) -> Option<Influence> {
        if let Some(known) = self.cache.get(&def) {
            return *known;
        }
        let f = *self.functions.get(&def)?;
        if self.pending.len() >= 32 || f.item.sig.params.len() > 128 {
            self.limited += 1;
            return None;
        }
        if !self.pending.insert(def) {
            return None;
        }
        let mut vars = f
            .item
            .sig
            .params
            .iter()
            .enumerate()
            .map(|(i, p)| (p.local, 1u128 << i))
            .collect();
        let mut left = 2048;
        let result = self.eval(f.body, &mut vars, &mut left, 0);
        self.pending.remove(&def);
        self.cache.insert(def, result);
        result
    }

    fn eval(
        &mut self,
        id: ExprId,
        vars: &mut HashMap<LocalId, u128>,
        left: &mut usize,
        depth: usize,
    ) -> Option<Influence> {
        if depth > 128 || *left == 0 {
            self.limited += 1;
            return None;
        }
        *left -= 1;
        let ctx = self.ctx;
        let mut out = Influence::default();
        match ctx.kind(id) {
            E::Unit | E::Lit(_) | E::Path(Res::Def(_)) => {}
            E::Path(Res::Local(v)) => out.result = *vars.get(v)?,
            E::Assert(c) => {
                let val = self.eval(*c, vars, left, depth + 1)?;
                out.checks = true;
                out.verified = val.result | val.verified;
            }
            E::Block(b) => {
                for s in &b.stmts {
                    let e = super::flow::statement(s)?;
                    let child = self.eval(e, vars, left, depth + 1)?;
                    out.merge_checks(child);
                    if let Stmt::Let { pat, .. } = s {
                        match ctx.hir.pats[*pat].kind {
                            PatKind::Wild => {}
                            PatKind::Bind(v) => {
                                vars.insert(v, child.result);
                            }
                            _ => return None,
                        }
                    }
                }
                if let Some(t) = b.tail {
                    let val = self.eval(t, vars, left, depth + 1)?;
                    out.merge_checks(val);
                    out.result = val.result;
                }
            }
            E::If {
                cond,
                then_branch,
                else_branch,
            } => {
                let test = self.eval(*cond, vars, left, depth + 1)?;
                out = test;
                for &e in std::iter::once(then_branch).chain(else_branch) {
                    let child = self.eval(e, vars, left, depth + 1)?;
                    if child.checks {
                        out.verified |= test.result;
                    }
                    out.result |= child.result;
                    out.merge_checks(child);
                }
            }
            E::Call { .. }
            | E::Binary {
                op: emela_resolve::hir::BinaryOp::Pipe,
                ..
            } => {
                let target = ctx.callee(id)?;
                let child = self.summarize(target)?;
                out.checks = child.checks;
                for (i, arg) in ctx.args(id)?.into_iter().enumerate() {
                    let bit = 1u128.checked_shl(i as u32)?;
                    let val = self.eval(arg, vars, left, depth + 1)?;
                    out.merge_checks(val);
                    if child.result & bit != 0 {
                        out.result |= val.result;
                    }
                    if child.verified & bit != 0 {
                        out.verified |= val.result;
                    }
                }
            }
            E::Binary { .. }
            | E::Unary { .. }
            | E::Field { .. }
            | E::Tuple(_)
            | E::List { .. }
            | E::Interpolated(_) => {
                for e in ctx.children_now(id) {
                    let val = self.eval(e, vars, left, depth + 1)?;
                    out.result |= val.result;
                    out.merge_checks(val);
                }
            }
            _ => return None,
        }
        Some(out)
    }
}

pub(super) fn discarded(ctx: &Context<'_>, ix: &Index, stmt: &Stmt) -> Option<ExprId> {
    match *stmt {
        Stmt::Expr(e) => Some(e),
        Stmt::Let { pat, value, .. }
            if match ctx.hir.pats[pat].kind {
                PatKind::Wild => true,
                PatKind::Bind(v) => {
                    ix.uses_of(v).is_empty() && !ctx.hir.locals[v].name.starts_with('_')
                }
                _ => false,
            } =>
        {
            Some(value)
        }
        _ => None,
    }
}
