//! Addresses in reports are for people. Keys for comparing two inspections
//! must survive a fresh compiler arena, comments and shifted lines.
use super::{Context, branches::syntax_key};
use crate::report::{Place, Report};
use emela_syntax::{
    SyntaxNode,
    ast::{AstNode, FnDecl, LocalFn},
};
use rowan::TextRange;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

pub(super) fn attach(ctx: &Context<'_>, report: &mut Report) {
    let sources = &ctx.analysis.sources;
    let roots: HashMap<_, _> = ctx
        .trees
        .iter()
        .map(|(&m, root)| {
            (
                sources.display_path(sources[ctx.analysis.files[m]].path()),
                root,
            )
        })
        .collect();
    // Related spans can point many times at the same large function.
    let mut cache = HashMap::new();
    let mut key = |at: &Place| {
        *cache.entry(at.clone()).or_insert_with(|| {
            let mut hash = Sha256::new();
            hash.update(at.path.replace('\\', "/"));
            if let Some(node) = anchor(&roots, at) {
                for p in node.ancestors() {
                    if let Some(name) = FnDecl::cast(p.clone())
                        .and_then(|f| f.name())
                        .or_else(|| LocalFn::cast(p).and_then(|f| f.name()))
                    {
                        hash.update([0]);
                        hash.update(name.text());
                    }
                }
                hash.update([0]);
                hash.update(syntax_key(&node));
            }
            hash.finalize()
        })
    };
    for d in &mut report.diagnostics {
        if d.source != crate::report::REPORT_SOURCE {
            continue;
        }
        let mut hash = Sha256::new();
        hash.update(d.id);
        if let Some(at) = &d.location {
            hash.update(key(at));
            if at.start.is_none() {
                hash.update(&d.message);
            }
        }
        for r in &d.related {
            hash.update(r.role);
            hash.update(key(&r.location));
        }
        use std::fmt::Write as _;
        let mut encoded = String::with_capacity(64);
        for byte in hash.finalize() {
            let _ = write!(encoded, "{byte:02x}");
        }
        d.fingerprint = Some(encoded);
    }
}

fn anchor(roots: &HashMap<String, &SyntaxNode>, at: &Place) -> Option<SyntaxNode> {
    let root = roots.get(&at.path)?;
    let range = TextRange::new(
        at.start.as_ref()?.byte.try_into().ok()?,
        at.end.as_ref()?.byte.try_into().ok()?,
    );
    if !root.text_range().contains_range(range) {
        return None;
    }
    match root.covering_element(range) {
        rowan::NodeOrToken::Token(t) => t.parent(),
        rowan::NodeOrToken::Node(n) => Some(n),
    }
}
