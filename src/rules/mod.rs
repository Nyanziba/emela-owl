//! Run rules only over the project's checked modules. Source spans, including
//! secondary locations, are interpreted in the same source table as the compiler.
mod branches;
mod checks;
mod duplicates;
mod functions;

use emela_driver::{Analysis, Typecheck, TypedProgram};
use emela_resolve::{
    ModuleId,
    hir::{DefId, ExprId, ExprKind, Program, Res, Span},
};
use emela_syntax::SyntaxNode;
use std::collections::{HashMap, HashSet};

use crate::report::{Finding, Place, Report};
use crate::rule::Rule;

pub fn project_module(analysis: &Analysis, module: ModuleId) -> bool {
    !analysis.modules.is_core(module) && !analysis.modules.is_dependency(module)
}

struct Context<'a> {
    analysis: &'a Analysis,
    hir: &'a Program,
    types: &'a emela_types::ProgramTypes,
    trees: HashMap<ModuleId, SyntaxNode>,
    tests: HashSet<DefId>,
    todo: Option<DefId>,
    panic: Option<DefId>,
    yes: Option<DefId>,
    no: Option<DefId>,
}

impl Context<'_> {
    fn place(&self, span: Span) -> Place {
        Place::span(
            &self.analysis.sources,
            emela_driver::Span::new(self.analysis.files[span.module], span.range),
        )
    }

    fn kind(&self, id: ExprId) -> &ExprKind {
        &self.hir.exprs[id].kind
    }

    fn expr_span(&self, id: ExprId) -> Span {
        self.hir.exprs[id].span
    }

    fn refers_to(&self, id: ExprId, def: Option<DefId>) -> bool {
        matches!(self.kind(id), ExprKind::Path(Res::Def(d)) if Some(*d) == def)
    }

    fn is_todo(&self, id: ExprId) -> bool {
        matches!(
            self.kind(id),
            ExprKind::Call { callee, args } if args.is_empty() && self.refers_to(*callee, self.todo)
        )
    }

    fn emit(&self, report: &mut Report, rule: Rule, span: Span) {
        report.push(rule, || Finding::lint(rule, self.place(span)));
    }

    fn sole_expr(&self, block: ExprId) -> Option<ExprId> {
        match self.kind(block) {
            ExprKind::Block(b) if b.stmts.is_empty() => b.tail,
            _ => None,
        }
    }
}

pub fn inspect(
    analysis: &Analysis,
    program: &TypedProgram,
    frontend: &Typecheck,
    report: &mut Report,
) {
    let hir = &program.hir;
    let ctx = Context {
        analysis,
        hir,
        types: &program.types,
        trees: analysis
            .files
            .iter()
            .filter(|(m, _)| project_module(analysis, *m))
            .filter_map(|(m, _)| frontend.parse_of(m).map(|parse| (m, parse.syntax())))
            .collect(),
        tests: program.tests.iter().map(|t| t.def).collect(),
        todo: hir.prelude_def("todo"),
        panic: hir.prelude_def("panic"),
        yes: hir.prelude_def("True"),
        no: hir.prelude_def("False"),
    };
    checks::run(&ctx, report);
    if report.selected(Rule::EL103) || report.selected(Rule::EL104) {
        functions::run(&ctx, report);
    }
    if report.selected(Rule::EL005) {
        branches::run(&ctx, report);
    }
}
