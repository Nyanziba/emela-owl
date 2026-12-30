//! A lossless comparison key for the supported HIR subset. Names of parameters
//! and bound locals are replaced by slots. Anything we cannot compare reliably
//! is skipped, with a count in the report. HashMap checks full keys on collision.
use std::collections::HashMap;
use std::hash::Hash;

use emela_resolve::hir::{
    Arg, BinaryOp, DefId, ExprId, ExprKind, Item, Literal, LocalId, LocalKind, PatId, PatKind, Res,
    Span, Stmt, StrPart, UnaryOp,
};
use emela_syntax::ast::AstNode;
use emela_types::{ParamKind, Row, Ty, TyParam};

use super::Context;
use super::functions::Function;
use crate::report::{Finding, Report};
use crate::rule::Rule::{EL103, EL203, EL204, EL212};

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
    TypeArgument(&'a Ty),
    SetArgument(&'a Row),
    Int(&'a str),
    Float(&'a str),
    String(&'a str),
    Unit,
    Local(usize),
    Definition(DefId),
    Unary(UnaryOp),
    Binary(BinaryOp),
    Interpolated(usize),
    Interpolation,
    Lambda(usize),
    PatternParameter,
    LocalFunction(LocalKind, usize),
    Match(usize),
    Escape(usize),
    Guard(bool),
    Pattern(&'a Ty),
    Constructor(DefId, Option<usize>, bool),
    Let,
    Pipe(bool),
    Receiver(usize),
    If(bool),
    Tuple(usize),
    List(usize, bool),
    Field(&'a str, Option<usize>, Option<DefId>, Option<DefId>),
    Update,
    Call(usize),
    NamedLocalArgument(usize),
    Argument(Option<&'a str>, usize),
    Block(usize, bool),
    Statement,
    Bind(&'a Ty),
    Discard,
    Assert,
    Fail,
    Divert,
    Rejoin(Option<DefId>),
}

pub(super) fn run(ctx: &Context<'_>, functions: &[Function<'_>], report: &mut Report) {
    let mut first = HashMap::<Key<'_>, (Span, DefId)>::new();
    let mut tests = HashMap::new();
    let mut exact_tests = HashMap::new();
    let mut fragments = HashMap::new();
    let mut library = HashMap::new();
    if report.selected(EL203) {
        for m in ctx.hir.modules.values().filter(|m| m.is_core) {
            for &def in &m.items {
                let Some(Item::Fn(item)) = ctx.hir.item(def) else {
                    continue;
                };
                let data = &ctx.hir.defs[def];
                if !data.is_pub || item.is_external || item.is_intrinsic {
                    continue;
                }
                let (Some(at), Some(body), Some(sig)) =
                    (data.span, item.body, ctx.types.sigs.get(def))
                else {
                    continue;
                };
                let f = Function {
                    def,
                    at,
                    item,
                    body,
                    signature: &sig.scheme,
                    synthetic: false,
                    ordinary: true,
                    decl: None,
                };
                if let Some((key, work)) = normalize(ctx, &f)
                    && (work >= 2
                        || (work >= 1
                            && matches!(data.name.as_str(), "is_empty" | "is_some" | "is_none")))
                {
                    library.entry(key).or_insert_with(|| {
                        (format!("{}.{}", m.name.segments().join("."), data.name), at)
                    });
                }
            }
        }
    }
    let mut skipped = 0;
    for f in functions {
        let test = ctx.tests.contains(&f.def) && report.selected(EL212);
        if !(test || f.ordinary) {
            continue;
        }
        let Some((key, work)) = normalize(ctx, f) else {
            if test {
                // With/handler scopes and other unsupported lowering are only
                // comparable as exact syntax in the same module. This retains
                // the provider, literal arguments, and statement boundaries.
                if let Some(body) = f.decl.as_ref().and_then(|d| d.body())
                    && ctx
                        .walk(f.body, false)
                        .any(|e| matches!(ctx.kind(e), ExprKind::Assert(_) | ExprKind::Call { .. }))
                {
                    let key = (f.at.module, super::branches::syntax_key(body.syntax()));
                    let at = *exact_tests.entry(key).or_insert(f.at);
                    if at != f.at {
                        report.push(EL212, || {
                            Finding::lint(EL212, ctx.place(f.at))
                                .related("earlier_test", ctx.place(at))
                        });
                    }
                } else {
                    *report.skipped.entry(EL212).or_default() += 1;
                }
            } else {
                skipped += 1;
            }
            continue;
        };
        if test {
            if key
                .body
                .iter()
                .any(|p| matches!(p, Part::Assert | Part::Call(_)))
            {
                let &mut at = tests.entry(key).or_insert(f.at);
                if at != f.at {
                    report.push(EL212, || {
                        Finding::lint(EL212, ctx.place(f.at)).related("earlier_test", ctx.place(at))
                    });
                }
            }
            continue;
        }
        if let Some((name, at)) = library.get(&key) {
            report.push(EL203, || {
                Finding::lint(EL203, ctx.place(f.at))
                    .message(format!(
                        "This implementation matches `{name}` in the Emela libraries."
                    ))
                    .related("library_definition", ctx.place(*at))
            });
        }
        if work < MIN_WORK {
            continue;
        }
        let (span, previous) = *first.entry(key).or_insert((f.at, f.def));
        if report.selected(EL204)
            && (previous == f.def || !report.selected(EL103))
            && !ctx.analysis.modules.is_test(f.at.module)
        {
            partial(ctx, f, &mut fragments, report);
        }
        if previous == f.def {
            continue;
        }
        report.push(EL103, || {
            let name = &ctx.hir.defs[f.def].name;
            let original = &ctx.hir.defs[previous].name;
            let other = if name == original {
                "the earlier definition".to_owned()
            } else {
                format!("`{original}`")
            };
            let finding = Finding::lint(EL103, ctx.place(f.at))
                .message(format!(
                    "`{name}` matches {other} after local renaming ({work} operations, same types)."
                ))
                .related("first_definition", ctx.place(span));
            if ctx.analysis.modules.is_test(f.at.module) || ctx.analysis.modules.is_test(span.module) {
                finding.hint("A test may compute its expected value independently. Keep that calculation independent of the implementation under test. Share only intentionally common test utilities.")
            } else {
                finding
            }
        });
    }
    if report.selected(EL103) {
        report.skipped.insert(EL103, skipped);
    }
    if report.selected(EL204) && skipped > 0 {
        report.skipped.insert(EL204, skipped);
    }
}

/// Compare fixed-size windows instead of comparing every pair of functions.
/// Only straight-line bindings participate. Consecutive matches against the
/// same source in the same order are emitted as one range.
fn partial<'a>(
    ctx: &'a Context<'a>,
    f: &Function<'a>,
    first: &mut HashMap<Vec<Part<'a>>, (DefId, usize, Span)>,
    report: &mut Report,
) {
    let ExprKind::Block(b) = ctx.kind(f.body) else {
        return;
    };
    let mut runs: Vec<(usize, DefId, usize, Span, Span)> = Vec::new();
    for (offset, window) in b.stmts.windows(3).enumerate() {
        let Some((key, span)) = fragment(ctx, window) else {
            continue;
        };
        let (def, start, other) = *first.entry(key).or_insert((f.def, offset, span));
        if def == f.def {
            continue;
        }
        if let Some((last, old, prior, at, base)) = runs.last_mut()
            && *last + 1 == offset
            && *old == def
            && *prior + 1 == start
        {
            *last = offset;
            *prior = start;
            at.range = at.range.cover(span.range);
            base.range = base.range.cover(other.range);
        } else {
            runs.push((offset, def, start, span, other));
        }
    }
    for (_, _, _, at, base) in runs {
        report.push(EL204, || {
            Finding::lint(EL204, ctx.place(at)).related("matching_statements", ctx.place(base))
        });
    }
}

fn fragment<'a>(ctx: &'a Context<'a>, window: &'a [Stmt]) -> Option<(Vec<Part<'a>>, Span)> {
    let mut encoder = Encoder {
        ctx,
        slots: HashMap::new(),
        body: Vec::new(),
        work: 0,
    };
    let mut span: Option<Span> = None;
    let mut external = false;
    for s in window {
        let Stmt::Let { pat, value, .. } = s else {
            return None;
        };
        let PatKind::Bind(_) = ctx.hir.pats[*pat].kind else {
            return None;
        };
        let start = ctx.hir.pats[*pat].span;
        let at = span.get_or_insert(start);
        at.range = at.range.cover(ctx.expr_span(*value).range);
        encoder.body.push(Part::Let);
        let mut pending = vec![*value];
        while let Some(id) = pending.pop() {
            if let Some(v) = ctx.local(id)
                && !encoder.slots.contains_key(&v)
            {
                external = true;
                encoder.slots.insert(v, encoder.slots.len());
            }
            if matches!(
                ctx.kind(id),
                ExprKind::Lambda { .. }
                    | ExprKind::Block(_)
                    | ExprKind::Match { .. }
                    | ExprKind::Escape { .. }
            ) {
                return None;
            }
            encoder.expression(id, &mut pending)?;
        }
        encoder.pattern(*pat)?;
    }
    (encoder.work >= 3 && external).then_some((encoder.body, span?))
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

fn normalize<'a>(ctx: &'a Context<'a>, f: &Function<'a>) -> Option<(Key<'a>, usize)> {
    if f.synthetic || !comparable(&f.signature.ty) {
        return None;
    }
    let mut encoder = Encoder {
        ctx,
        slots: f
            .item
            .sig
            .params
            .iter()
            .enumerate()
            .map(|(i, p)| (p.local, i))
            .collect(),
        body: Vec::new(),
        work: 0,
    };
    let mut pending = vec![f.body];
    while let Some(id) = pending.pop() {
        encoder.expression(id, &mut pending)?;
    }
    Some((
        Key {
            ty: &f.signature.ty,
            params: &f.signature.params,
            suspend: f.item.sig.is_suspend,
            body: encoder.body,
        },
        encoder.work,
    ))
}

// HIR LocalIds are distinct even for shadowed bindings in different arms.
// Register all the binders of a construct before visiting its child expressions.
struct Encoder<'a> {
    ctx: &'a Context<'a>,
    slots: HashMap<LocalId, usize>,
    body: Vec<Part<'a>>,
    work: usize,
}

impl<'a> Encoder<'a> {
    fn bind(&mut self, local: LocalId) -> Option<()> {
        let ty = self.ctx.types.locals.get(local)?;
        if !comparable(ty) || self.slots.insert(local, self.slots.len()).is_some() {
            return None;
        }
        self.body.push(Part::Bind(ty));
        Some(())
    }

    fn literal(&mut self, value: &'a Literal) {
        self.body.push(match value {
            Literal::Int(s) => Part::Int(s),
            Literal::Float(s) => Part::Float(s),
            Literal::String(s) => Part::String(s),
        });
    }

    fn pattern(&mut self, root: PatId) -> Option<()> {
        let ctx = self.ctx;
        let mut pending = vec![root];
        while let Some(id) = pending.pop() {
            let pat = &ctx.hir.pats[id].kind;
            // The wildcard of an escape arm can cover several error types.
            if matches!(pat, PatKind::Wild) {
                self.body.push(Part::Discard);
                continue;
            }
            let ty = ctx.types.pats.get(id)?;
            if !comparable(ty) {
                return None;
            }
            self.body.push(Part::Pattern(ty));
            match pat {
                PatKind::Bind(local) => self.bind(*local)?,
                PatKind::Lit(lit) => self.literal(lit),
                PatKind::Unit => self.body.push(Part::Unit),
                PatKind::Const(Res::Def(def)) => self.body.push(Part::Definition(*def)),
                PatKind::Tuple(elems) => {
                    self.body.push(Part::Tuple(elems.len()));
                    pending.extend(elems.iter().rev());
                }
                PatKind::List { elems, rest } => {
                    self.body.push(Part::List(elems.len(), rest.is_some()));
                    if let Some(rest) = rest {
                        match rest.binding {
                            Some(v) => self.bind(v)?,
                            None => self.body.push(Part::Discard),
                        }
                    }
                    pending.extend(elems.iter().rev());
                }
                PatKind::Ctor {
                    res: Res::Def(def),
                    args,
                    rest,
                } => {
                    self.body
                        .push(Part::Constructor(*def, args.as_ref().map(Vec::len), *rest));
                    if let Some(args) = args {
                        let fields = positions(ctx.types.pat_fields.get(id)?);
                        for arg in args {
                            self.body.push(Part::Argument(
                                arg.label.as_ref().map(|l| l.name.as_str()),
                                *fields.get(&arg.pat)?,
                            ));
                        }
                        pending.extend(args.iter().rev().map(|a| a.pat));
                    }
                }
                _ => return None,
            }
        }
        Some(())
    }

    fn metadata(&mut self, id: ExprId) -> Option<()> {
        let types = self.ctx.types;
        let ty = types.exprs.get(id)?;
        if !comparable(ty) || types.members.get(id).is_some() || types.narrowings.get(id).is_some()
        {
            return None;
        }
        self.body.push(Part::Type(ty));
        // Emela allocates an unused inference variable at each set parameter
        // position. The actual argument there is a row (fails or uses).
        let args = types
            .type_args
            .get(id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let rows = types
            .type_rows
            .get(id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        if !args.is_empty() || !rows.is_empty() {
            let def = match self.ctx.kind(id) {
                ExprKind::Path(Res::Def(def)) => *def,
                ExprKind::Field { .. } => *types.methods.get(id)?,
                _ => return None,
            };
            let params = &types.sigs.get(def)?.scheme.params;
            if args.len() != params.len() || rows.len() != params.len() {
                return None;
            }
            for ((param, ty), row) in params.iter().zip(args).zip(rows) {
                self.body.push(match param.kind {
                    ParamKind::Type if comparable(ty) && row.is_empty() => Part::TypeArgument(ty),
                    ParamKind::Set if row.vars().next().is_none() => Part::SetArgument(row),
                    _ => return None,
                });
            }
        }
        Some(())
    }

    // The compiler stores argument slots on the pipe itself. Its right-hand
    // call is syntax, not an independently checked or evaluated expression.
    fn call(
        &mut self,
        id: ExprId,
        callee: ExprId,
        args: &'a [Arg],
        input: Option<ExprId>,
    ) -> Option<()> {
        let ctx = self.ctx;
        let formals = positions(ctx.types.calls.get(id)?);
        let method = ctx.types.methods.get(callee).is_some();
        if formals.len() != args.len() + usize::from(method) + usize::from(input.is_some()) {
            return None;
        }
        self.body.push(Part::Call(args.len()));
        if let Some(input) = input {
            self.body.push(Part::Argument(None, *formals.get(&input)?));
        }
        if method {
            let ExprKind::Field { base, .. } = ctx.kind(callee) else {
                return None;
            };
            self.body.push(Part::Receiver(*formals.get(base)?));
        }
        // Loop initializers use parameter names as labels. Local parameter
        // names may change, but the resolved slot and evaluation order must not.
        let local = matches!(ctx.kind(callee), ExprKind::Path(Res::Local(v))
            if matches!(ctx.hir.locals[*v].kind, LocalKind::Loop | LocalKind::LocalFn));
        for arg in args {
            let slot = *formals.get(&arg.value)?;
            self.body.push(match &arg.label {
                Some(_) if local => Part::NamedLocalArgument(slot),
                label => Part::Argument(label.as_ref().map(|l| l.name.as_str()), slot),
            });
        }
        self.work += 1;
        Some(())
    }

    fn expression(&mut self, id: ExprId, pending: &mut Vec<ExprId>) -> Option<()> {
        self.metadata(id)?;
        let ctx = self.ctx;
        match ctx.kind(id) {
            ExprKind::Lit(lit) => self.literal(lit),
            ExprKind::Unit => self.body.push(Part::Unit),
            ExprKind::Path(Res::Def(d)) => self.body.push(Part::Definition(*d)),
            ExprKind::Path(Res::Local(v)) => self.body.push(Part::Local(*self.slots.get(v)?)),
            ExprKind::Interpolated(parts) => {
                self.body.push(Part::Interpolated(parts.len()));
                for part in parts {
                    self.body.push(match part {
                        StrPart::Text(text) => Part::String(text),
                        StrPart::Interp(_) => Part::Interpolation,
                    });
                }
            }
            ExprKind::Lambda { params, .. } => {
                self.body.push(Part::Lambda(params.len()));
                for p in params {
                    // Destructuring parameters start with an implicit let
                    // in the body. The ordinary pattern encoder checks it.
                    match ctx.hir.locals[p.local].kind {
                        LocalKind::LambdaParam => {}
                        LocalKind::PatParam => self.body.push(Part::PatternParameter),
                        _ => return None,
                    }
                    self.bind(p.local)?;
                }
            }
            ExprKind::Unary { op, .. } => {
                self.body.push(Part::Unary(*op));
                self.work += 1;
            }
            ExprKind::Binary {
                op: BinaryOp::Pipe,
                lhs,
                rhs,
            } => {
                let (callee, args, explicit) = match ctx.kind(*rhs) {
                    ExprKind::Call { callee, args } => (*callee, args.as_slice(), true),
                    _ => (*rhs, &[][..], false),
                };
                self.body.push(Part::Pipe(explicit));
                self.call(id, callee, args, Some(*lhs))?;
                pending.extend(args.iter().rev().map(|a| a.value));
                pending.extend([callee, *lhs]);
                return Some(());
            }
            ExprKind::Binary { op, .. } => {
                self.body.push(Part::Binary(*op));
                self.work += 1;
            }
            ExprKind::If { else_branch, .. } => {
                self.body.push(Part::If(else_branch.is_some()));
                self.work += 1;
            }
            ExprKind::Match { arms, .. } | ExprKind::Escape { arms, .. } => {
                self.body
                    .push(if matches!(ctx.kind(id), ExprKind::Match { .. }) {
                        Part::Match(arms.len())
                    } else {
                        Part::Escape(arms.len())
                    });
                for arm in arms {
                    self.body.push(Part::Guard(arm.guard.is_some()));
                    self.pattern(arm.pat)?;
                }
                self.work += 1;
            }
            ExprKind::Tuple(xs) => self.body.push(Part::Tuple(xs.len())),
            ExprKind::List { elems, rest } => {
                self.body.push(Part::List(elems.len(), rest.is_some()))
            }
            ExprKind::Field { name, .. } => {
                let method = ctx.types.methods.get(id).copied();
                let op = ctx.types.ops.get(id).copied();
                let field = ctx.types.fields.get(id).copied();
                if method.is_none() && op.is_none() && field.is_none() {
                    return None;
                }
                self.body.push(Part::Field(&name.name, field, method, op));
            }
            ExprKind::Call { callee, args } => self.call(id, *callee, args, None)?,
            ExprKind::Update { ctor, fields, .. } => {
                self.body.push(Part::Update);
                self.call(id, *ctor, fields, None)?;
            }
            ExprKind::Divert(_) => {
                self.body.push(Part::Divert);
                self.work += 1;
            }
            ExprKind::Rejoin { error, .. } => {
                self.body.push(Part::Rejoin(match error {
                    Some((Res::Def(def), _)) => Some(*def),
                    Some(_) => return None,
                    None => None,
                }));
                self.work += 1;
            }
            ExprKind::Block(block) => {
                self.body
                    .push(Part::Block(block.stmts.len(), block.tail.is_some()));
                for s in &block.stmts {
                    match s {
                        Stmt::Let { pat, .. } => {
                            self.body.push(Part::Let);
                            self.pattern(*pat)?;
                            self.work += 1;
                        }
                        Stmt::Expr(_) => self.body.push(Part::Statement),
                        Stmt::LocalFn(f) => {
                            let kind = ctx.hir.locals[f.local].kind;
                            if !matches!(kind, LocalKind::Loop | LocalKind::LocalFn)
                                || f.sig.is_suspend
                                || !f.sig.type_params.is_empty()
                            {
                                return None;
                            }
                            self.body
                                .push(Part::LocalFunction(kind, f.sig.params.len()));
                            self.bind(f.local)?;
                            for param in &f.sig.params {
                                self.bind(param.local)?;
                            }
                            // child_exprs includes the function body exactly once.
                        }
                    }
                }
            }
            ExprKind::Assert(_) => self.body.push(Part::Assert),
            ExprKind::Fail(_) => self.body.push(Part::Fail),
            _ => return None,
        }
        pending.extend(ctx.hir.child_exprs(id).into_iter().rev());
        Some(())
    }
}

// Map a written argument (or field pattern) back to its formal slot. Keep
// source order in the key, since evaluating the arguments may have effects.
fn positions<T: Copy + Hash + Eq>(values: &[Option<T>]) -> HashMap<T, usize> {
    values
        .iter()
        .enumerate()
        .filter_map(|(i, v)| v.map(|v| (v, i)))
        .collect()
}
