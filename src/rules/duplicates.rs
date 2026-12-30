//! A lossless comparison key for the supported HIR subset. Names of parameters
//! and bound locals are replaced by slots. Anything we cannot compare reliably
//! is skipped, with a count in the report. HashMap checks full keys on collision.
use std::collections::HashMap;
use std::mem::{Discriminant, discriminant};

use emela_resolve::hir::{
    BinaryOp, DefId, ExprId, ExprKind, Literal, LocalId, PatKind, Res, Span, Stmt, UnaryOp,
};
use emela_types::{Row, Ty, TyParam};

use super::Context;
use super::functions::Function;
use crate::report::{Finding, Report};
use crate::rule::Rule::EL103;

const MIN_WORK: usize = 3;

#[derive(PartialEq, Eq, Hash)]
struct Key<'a> {
    ty: &'a Ty,
    params: &'a [TyParam],
    suspend: bool,
    body: Vec<Part<'a>>,
}

// Each expression has a type followed by an operation with a fixed or explicit
// child count. A block records its statement kinds before the child expressions.
#[derive(PartialEq, Eq, Hash)]
enum Part<'a> {
    Type(&'a Ty),
    Instantiation(&'a [Ty], &'a [Row]),
    Int(&'a str),
    Float(&'a str),
    String(&'a str),
    Unit,
    Local(usize),
    Definition(DefId),
    Unary(Discriminant<UnaryOp>),
    Binary(Discriminant<BinaryOp>),
    If(bool),
    Tuple(usize),
    List(usize, bool),
    Field(&'a str, Option<usize>, Option<DefId>, Option<DefId>),
    Call(usize),
    Argument(Option<&'a str>, usize),
    Block(usize, bool),
    Statement,
    Bind(&'a Ty),
    Discard,
    Assert,
    Fail,
}

pub(super) fn run(ctx: &Context<'_>, functions: &[Function<'_>], report: &mut Report) {
    let mut first = HashMap::<Key<'_>, (Span, DefId)>::new();
    let mut skipped = 0;
    for f in functions {
        let Some((key, work)) = normalize(ctx, f) else {
            skipped += 1;
            continue;
        };
        if work < MIN_WORK {
            continue;
        }
        let (span, previous) = *first.entry(key).or_insert((f.at, f.def));
        if previous == f.def {
            continue;
        }
        report.push(EL103,||Finding::lint(EL103,ctx.place(f.at))
            .message(format!("Functions `{}` and `{}` have matching typed bodies after local renaming ({work} operations).",
                ctx.hir.defs[f.def].name,ctx.hir.defs[previous].name))
            .related("first_definition",ctx.place(span)));
    }
    report.skipped.insert(EL103, skipped);
}

fn comparable(ty: &Ty) -> bool {
    let mut valid = true;
    ty.visit(&mut |part| match part {
        Ty::Error | Ty::Var(_) | Ty::Cap(..) => valid = false,
        Ty::Set(_, set) if set.vars().next().is_some() => valid = false,
        Ty::Fn(f) if f.fails.vars().chain(f.uses.vars()).next().is_some() => valid = false,
        _ => {}
    });
    valid
}

fn normalize<'a>(ctx: &'a Context<'_>, f: &Function<'a>) -> Option<(Key<'a>, usize)> {
    if f.synthetic || !comparable(&f.signature.ty) {
        return None;
    }
    let mut slots: HashMap<LocalId, usize> = f
        .item
        .sig
        .params
        .iter()
        .enumerate()
        .map(|(i, p)| (p.local, i))
        .collect();
    let mut body = Vec::new();
    let mut work = 0;
    let mut pending = vec![f.body];
    while let Some(id) = pending.pop() {
        let ty = ctx.types.exprs.get(id)?;
        if !comparable(ty)
            || ctx.types.members.get(id).is_some()
            || ctx.types.narrowings.get(id).is_some()
        {
            return None;
        }
        body.push(Part::Type(ty));
        let args = ctx
            .types
            .type_args
            .get(id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let rows = ctx
            .types
            .type_rows
            .get(id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        if !args.is_empty() || !rows.is_empty() {
            if !args.iter().all(comparable) || rows.iter().any(|r| r.vars().next().is_some()) {
                return None;
            }
            body.push(Part::Instantiation(args, rows));
        }
        match ctx.kind(id) {
            ExprKind::Lit(Literal::Int(s)) => body.push(Part::Int(s)),
            ExprKind::Lit(Literal::Float(s)) => body.push(Part::Float(s)),
            ExprKind::Lit(Literal::String(s)) => body.push(Part::String(s)),
            ExprKind::Unit => body.push(Part::Unit),
            ExprKind::Path(Res::Def(d)) => body.push(Part::Definition(*d)),
            ExprKind::Path(Res::Local(v)) => body.push(Part::Local(*slots.get(v)?)),
            ExprKind::Unary { op, .. } => {
                body.push(Part::Unary(discriminant(op)));
                work += 1;
            }
            ExprKind::Binary {
                op: BinaryOp::Pipe, ..
            } => return None,
            ExprKind::Binary { op, .. } => {
                body.push(Part::Binary(discriminant(op)));
                work += 1;
            }
            ExprKind::If { else_branch, .. } => {
                body.push(Part::If(else_branch.is_some()));
                work += 1;
            }
            ExprKind::Tuple(xs) => body.push(Part::Tuple(xs.len())),
            ExprKind::List { elems, rest } => body.push(Part::List(elems.len(), rest.is_some())),
            ExprKind::Field { name, .. } => {
                let method = ctx.types.methods.get(id).copied();
                let op = ctx.types.ops.get(id).copied();
                let field = ctx.types.fields.get(id).copied();
                if method.is_none() && op.is_none() && field.is_none() {
                    return None;
                }
                body.push(Part::Field(&name.name, field, method, op));
            }
            ExprKind::Call { callee, args } => {
                // Retain the mapping to formals as well as original evaluation order.
                let values = ctx.types.calls.get(id)?;
                let positions: HashMap<ExprId, usize> = values
                    .iter()
                    .enumerate()
                    .filter_map(|(i, v)| v.map(|v| (v, i)))
                    .collect();
                if positions.len()
                    != args.len() + usize::from(ctx.types.methods.get(*callee).is_some())
                {
                    return None;
                }
                body.push(Part::Call(args.len()));
                for arg in args {
                    body.push(Part::Argument(
                        arg.label.as_ref().map(|l| l.name.as_str()),
                        *positions.get(&arg.value)?,
                    ));
                }
                work += 1;
            }
            ExprKind::Block(block) => {
                body.push(Part::Block(block.stmts.len(), block.tail.is_some()));
                for s in &block.stmts {
                    match s {
                        Stmt::Let { pat, .. } => {
                            match ctx.hir.pats[*pat].kind {
                                PatKind::Bind(v) => {
                                    let ty = ctx.types.locals.get(v)?;
                                    if !comparable(ty) {
                                        return None;
                                    }
                                    slots.insert(v, slots.len());
                                    body.push(Part::Bind(ty));
                                }
                                PatKind::Wild => body.push(Part::Discard),
                                _ => return None,
                            }
                            work += 1;
                        }
                        Stmt::Expr(_) => body.push(Part::Statement),
                        Stmt::LocalFn(_) => return None,
                    }
                }
            }
            ExprKind::Assert(_) => body.push(Part::Assert),
            ExprKind::Fail(_) => body.push(Part::Fail),
            _ => return None,
        }
        pending.extend(ctx.hir.child_exprs(id).into_iter().rev());
    }
    Some((
        Key {
            ty: &f.signature.ty,
            params: &f.signature.params,
            suspend: f.item.sig.is_suspend,
            body,
        },
        work,
    ))
}
