//! Compare written if blocks. The HIR also contains synthetic if expressions
//! (for example from ensure) with no two branch ranges in the source.
use emela_resolve::hir::ExprKind;
use emela_syntax::{
    SyntaxKind, SyntaxNode,
    ast::{AstNode, Expr, IfExpr},
};
use rowan::{NodeOrToken, WalkEvent};
use std::collections::HashSet;

use super::Context;
use crate::report::{Finding, Place, Report};
use crate::rule::Rule::{EL001, EL005};

pub(super) fn run(ctx: &Context<'_>, report: &mut Report) {
    // Suppress the redundant warning only when the stub rule is selected.
    let stubs = if report.selected(EL001) {
        stub_branches(ctx)
    } else {
        HashSet::new()
    };
    for (&module, root) in &ctx.trees {
        for branch in root.descendants().filter_map(IfExpr::cast) {
            let (Some(a), Some(Expr::BlockExpr(b))) = (branch.then_branch(), branch.else_branch())
            else {
                continue;
            };
            if stubs.contains(&emela_resolve::hir::Span {
                module,
                range: branch.syntax().text_range(),
            }) {
                continue;
            }
            if shape(a.syntax()).eq(shape(b.syntax())) {
                let place = |n: &SyntaxNode| {
                    Place::span(
                        &ctx.analysis.sources,
                        emela_driver::Span::new(ctx.analysis.files[module], n.text_range()),
                    )
                };
                report.push(EL005, || {
                    Finding::lint(EL005, place(b.syntax()))
                        .related("other_branch", place(a.syntax()))
                });
            }
        }
    }
}

fn stub_branches(ctx: &Context<'_>) -> HashSet<emela_resolve::hir::Span> {
    let mut stubs = HashSet::new();
    for (_, expr) in ctx.hir.exprs.iter() {
        if let ExprKind::If {
            then_branch,
            else_branch: Some(other),
            ..
        } = &expr.kind
            && ctx
                .sole_expr(*then_branch)
                .is_some_and(|id| ctx.is_todo(id))
            && ctx.sole_expr(*other).is_some_and(|id| ctx.is_todo(id))
        {
            stubs.insert(expr.span);
        }
    }
    stubs
}

// Keep node boundaries: removing just the whitespace from text would also
// remove the distinction between separate statements and a continued line.
fn shape(node: &SyntaxNode) -> impl Iterator<Item = (bool, SyntaxKind, Option<String>)> {
    node.preorder_with_tokens().filter_map(|event| match event {
        WalkEvent::Enter(NodeOrToken::Node(n)) => Some((true, n.kind(), None)),
        WalkEvent::Leave(NodeOrToken::Node(n)) => Some((false, n.kind(), None)),
        WalkEvent::Enter(NodeOrToken::Token(t))
            if !t.kind().is_trivia() && t.kind() != SyntaxKind::NEWLINE =>
        {
            Some((true, t.kind(), Some(t.text().to_owned())))
        }
        _ => None,
    })
}
pub(super) fn syntax_key(node: &SyntaxNode) -> String {
    use std::fmt::Write;
    let mut key = String::new();
    for (enter, kind, token) in shape(node) {
        // Frame each token to distinguish both arbitrary text and newlines
        // that split statements. Trivia and continued lines are not syntax.
        let text = token.as_deref().unwrap_or_default();
        let _ = write!(
            key,
            "{}{}.{}:{}",
            if enter { '+' } else { '-' },
            kind as u16,
            text.len(),
            text
        );
    }
    key
}
