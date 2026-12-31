//! Run rules only over the project's checked modules. Source spans, including
//! secondary locations, are interpreted in the same source table as the compiler.
mod branches;
mod checks;
mod data;
mod design;
pub(crate) mod diff;
mod duplicates;
mod edits;
mod effects;
mod flow;
mod functions;
mod identity;
mod lifetime;
mod logic;
mod metrics;
mod mistakes;
mod oracles;
mod performance;
mod quality;
mod trust;
mod values;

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

pub(crate) fn inspect_syntax(
    root: &SyntaxNode,
    report: &mut Report,
    place: impl Fn(rowan::TextRange) -> Place,
) {
    if report.selected(Rule::EL005) {
        branches::inspect_tree(root, report, &place, |_| false);
    }
    if report.selected(Rule::EL407) || report.complexity.is_some() {
        metrics::inspect_tree(root, report, place);
    }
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
    historical: bool,
) -> Option<diff::Snapshot> {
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
    let diff = historical || report.reference.is_some();
    let need_flow = diff
        || report.inputs.plan.is_some()
        || report.selected(Rule::EL104)
        || report.any(Rule::EL201, Rule::EL406)
        || report.any(Rule::EL601, Rule::EL658);
    let fns = if need_flow || report.selected(Rule::EL103) {
        functions::collect(&ctx)
    } else {
        Vec::new()
    };
    if !historical || report.inputs.collect_keys {
        checks::run(&ctx, report);
        if [Rule::EL103, Rule::EL203, Rule::EL204, Rule::EL212]
            .into_iter()
            .any(|r| report.selected(r))
        {
            duplicates::run(&ctx, &fns, report);
        }
    }
    let mut snapshot = None;
    if need_flow {
        let index = flow::Index::build(&ctx);
        if diff {
            snapshot = Some(diff::capture(
                &ctx,
                &fns,
                &index,
                historical && report.selected(Rule::EL518),
            ));
            if historical && !report.inputs.collect_keys {
                return snapshot;
            }
        }
        if report.selected(Rule::EL104) || report.selected(Rule::EL205) {
            functions::wrappers(&ctx, &fns, &index.values, report);
        }
        if report.any(Rule::EL601, Rule::EL658) {
            let mut data = data::Data::new(&ctx, &index, &fns);
            lifetime::run(&data, &fns, report);
            design::run(&ctx, &fns, report);
            mistakes::run(&data, &fns, report);
            values::run(&mut data, &fns, report);
            trust::run(&mut data, &fns, report);
        }
        logic::run(&ctx, &index, &fns, report);
        quality::run(&ctx, &index, &fns, report);
        oracles::run(&ctx, &index, &fns, report);
        effects::run(&ctx, &index, &fns, report);
        performance::run(&ctx, &index, &fns, report);
    }
    if report.complexity.is_some() || report.selected(Rule::EL407) {
        metrics::run(&ctx, report);
    }
    if report.selected(Rule::EL005) {
        branches::run(&ctx, report);
    }
    if report.inputs.plan.is_some() {
        edits::collect(&ctx, &fns, report);
    }
    if report.inputs.collect_keys {
        identity::attach(&ctx, report);
    }
    snapshot
}
