//! Count the written control flow once, before lowering for, ensure or ?.
use super::Context;
use crate::report::Place;
use crate::{
    report::{Complexity, Finding, Report},
    rule::Rule::EL407,
};
use emela_syntax::{
    SyntaxKind::*,
    SyntaxNode,
    ast::{AstNode, FnDecl, LocalFn},
};
use rowan::TextRange;

#[derive(Clone, Copy, Default)]
pub(super) struct Score {
    pub decisions: usize,
    pub nesting: usize,
}

pub(super) fn score(body: &SyntaxNode) -> Score {
    let mut score = Score::default();
    let mut stack = vec![(body.clone(), 0)];
    while let Some((n, depth)) = stack.pop() {
        let branch = match n.kind() {
            LOCAL_FN | FN_DECL => continue,
            IF_EXPR | LOOP_EXPR | MATCH_EXPR | ESCAPE_EXPR => true,
            #[cfg(not(feature = "emela-0-29"))]
            FOR_EXPR | ENSURE_STMT => true,
            _ => false,
        };
        let chained = n.kind() == IF_EXPR && n.parent().is_some_and(|p| p.kind() == IF_EXPR);
        let depth = depth + usize::from(branch && !chained);
        score.nesting = score.nesting.max(depth);
        score.decisions += usize::from(branch || n.kind() == MATCH_GUARD);
        for item in n.children_with_tokens() {
            if let Some(node) = item.as_node() {
                stack.push((node.clone(), depth));
            } else if matches!(item.kind(), AMP2 | PIPE2) {
                score.decisions += 1;
            }
        }
    }
    score
}

pub(super) fn run(ctx: &Context<'_>, report: &mut Report) {
    for (&module, root) in &ctx.trees {
        inspect_tree(root, report, |range| {
            ctx.place(emela_resolve::hir::Span { module, range })
        });
    }
}

pub(super) fn inspect_tree(
    root: &SyntaxNode,
    report: &mut Report,
    place: impl Fn(TextRange) -> Place,
) {
    for node in root.descendants() {
        let (name, body) = if let Some(f) = FnDecl::cast(node.clone()) {
            (f.name(), f.body())
        } else if let Some(f) = LocalFn::cast(node) {
            (f.name(), f.body())
        } else {
            continue;
        };
        let (Some(name), Some(body)) = (name, body) else {
            continue;
        };
        let s = score(body.syntax());
        let at = name.text_range();
        if s.decisions >= 10 || s.nesting >= 5 {
            report.push(EL407, || {
                Finding::lint(EL407, place(at)).message(format!(
                    "This function has {} decisions and a maximum nesting depth of {}.",
                    s.decisions, s.nesting
                ))
            });
        }
        if let Some(rows) = &mut report.complexity {
            rows.push(Complexity {
                location: place(at),
                name: name.text().to_owned(),
                decisions: s.decisions,
                max_nesting: s.nesting,
            });
        }
    }
}
