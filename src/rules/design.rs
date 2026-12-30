//! Whole-project rules operate on the compiler's module graph. Policy never
//! changes how imports resolve or which dependencies are fetched.
use super::{Context, checks, functions::Function};
use crate::{
    config,
    report::{Finding, Place, Report},
    rule::Rule::*,
};
use emela_resolve::hir::{BinaryOp, DefId, DefModule, ExprId, ExprKind as E, Fields, Item, Span};
use emela_types::Ty;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub(crate) fn packages(src: &str) -> Result<BTreeSet<(String, String)>, String> {
    let mut out = BTreeSet::new();
    let doc = toml::from_str::<toml::Table>(src).map_err(|e| e.to_string())?;
    for key in ["dependencies", "dev-dependencies"] {
        if let Some(deps) = doc.get(key).and_then(toml::Value::as_table) {
            for name in deps.keys() {
                out.insert((key.into(), name.clone()));
            }
        }
    }
    Ok(out)
}

fn under(name: &str, root: &str) -> bool {
    name == root || name.strip_prefix(root).is_some_and(|s| s.starts_with('.'))
}

pub(super) fn run(ctx: &Context<'_>, fns: &[Function<'_>], report: &mut Report) {
    if !report.any(EL651, EL658) {
        return;
    }
    let policy = report.inputs.policy.clone();
    let map = &ctx.analysis.modules;
    let modules: Vec<_> = map.iter().map(|(_, m)| m.name.to_string()).collect();
    if report.selected(EL651) {
        for edge in &policy.deny_imports {
            for module in [&edge.from, &edge.to] {
                if !modules.iter().any(|m| under(m, module)) {
                    report.fail(config::invalid(format!(
                        "unknown module {module} in deny_imports"
                    )));
                }
            }
        }
    }
    if report.selected(EL658) {
        for name in &policy.forbid_calls {
            if let Some((module, _)) = name.rsplit_once('.')
                && !modules.iter().any(|s| s == module)
            {
                report.fail(config::invalid(format!(
                    "unknown module {module} in forbid_calls"
                )));
            }
        }
    }

    let mut imports = HashSet::new();
    let mut seen_from_other = HashSet::new();
    let mut by_module = BTreeMap::<_, Vec<_>>::new();
    for f in fns.iter().filter(|f| f.ordinary) {
        by_module.entry(f.at.module).or_default().push(f);
        if report.selected(EL653)
            && let Some(max) = policy.max_coupling
        {
            let mut targets = BTreeMap::new();
            for e in ctx.walk(f.body, false) {
                if let Some(d) = ctx.callee(e)
                    && let DefModule::Source(m) = ctx.hir.defs[d].module
                    && m != f.at.module
                {
                    targets
                        .entry(ctx.hir.modules[m].name.to_string())
                        .or_insert(e);
                }
            }
            if targets.len() > max {
                report.push(EL653, || {
                    let mut d = Finding::lint(EL653, ctx.place(f.at)).message(format!(
                        "This function calls {} modules (limit {max}).",
                        targets.len()
                    ));
                    for &e in targets.values().take(10) {
                        d = d.related("module_call", ctx.place(ctx.expr_span(e)));
                    }
                    d
                });
            }
        }
    }
    for (id, e) in ctx.hir.exprs.iter() {
        if !ctx.trees.contains_key(&e.span.module) {
            continue;
        }
        if let Some(def) = ctx.resolved(id)
            && matches!(ctx.hir.defs[def].module,DefModule::Source(m) if m!=e.span.module)
        {
            seen_from_other.insert(def);
        }
        if report.selected(EL658)
            && let Some(d) = ctx.callee(id)
            && let DefModule::Source(m) = ctx.hir.defs[d].module
        {
            let name = format!("{}.{}", ctx.hir.modules[m].name, ctx.hir.defs[d].name);
            if policy.forbid_calls.contains(&name) {
                report.push(EL658, || {
                    Finding::lint(EL658, ctx.place(e.span))
                        .message(format!("The project forbids calls to `{name}`."))
                });
            }
        }
        if report.selected(EL657) {
            combinators(ctx, id, report);
        }
    }

    for (&m, functions) in &by_module {
        if map.is_test(m) {
            continue;
        }
        if let Some(max) = policy.max_module_functions
            && functions.len() > max
        {
            report.push(EL652, || {
                Finding::lint(EL652, ctx.place(functions[max].at)).message(format!(
                    "Module {} contains {} functions (limit {max}).",
                    ctx.hir.modules[m].name,
                    functions.len()
                ))
            });
        }
        if let Some(max) = policy.max_public_functions {
            let exposed: Vec<_> = functions
                .iter()
                .filter(|f| ctx.hir.defs[f.def].is_pub && !seen_from_other.contains(&f.def))
                .collect();
            if exposed.len() > max {
                report.push(EL654, || {
                    Finding::lint(EL654, ctx.place(exposed[max].at))
                        .message(format!(
                            "{} public functions have no use outside this module in this application (limit {max}).",
                            exposed.len()
                        ))
                });
            }
        }
    }
    for &m in ctx.trees.keys() {
        let from = ctx.hir.modules[m].name.to_string();
        for import in ctx.analysis.graph.imports(m) {
            if let Some(p) = map.package_of(import.target) {
                imports.insert(p.name.to_string());
            }
            let to = ctx.hir.modules[import.target].name.to_string();
            if policy
                .deny_imports
                .iter()
                .any(|edge| under(&from, &edge.from) && under(&to, &edge.to))
            {
                report.push(EL651, || {
                    Finding::lint(
                        EL651,
                        ctx.place(Span {
                            module: m,
                            range: import.range,
                        }),
                    )
                    .message(format!(
                        "The policy forbids `{from}` from importing `{to}`."
                    ))
                });
            }
        }
    }
    if report.selected(EL655)
        && let Some(src) = &report.inputs.manifest
    {
        match packages(src) {
            Ok(pkgs) => {
                for (kind, name) in pkgs {
                    if !imports.contains(&name) {
                        report.push(EL655, || {
                            Finding::lint(EL655, Place::at_path("Pome.toml".into())).message(
                                format!("No checked module imports `{name}` from [{kind}]."),
                            )
                        });
                    }
                }
            }
            Err(e) => report.fail(config::invalid(e)),
        }
    }
    if report.selected(EL656) {
        records(ctx, fns, report);
    }
}

fn records(ctx: &Context<'_>, fns: &[Function<'_>], report: &mut Report) {
    let mut converted = HashSet::new();
    for f in fns {
        if let Ty::Fn(sig) = &f.signature.ty
            && let ([Ty::Named(a, _)], Ty::Named(b, _)) = (sig.params.as_slice(), &sig.ret)
        {
            converted.insert((ctx.types.ty_table.def(*a), ctx.types.ty_table.def(*b)));
        }
    }
    let mut shapes = HashMap::<Vec<(&str, &Ty)>, (DefId, Span)>::new();
    let mut defs: Vec<_> = ctx
        .hir
        .items
        .iter()
        .filter_map(|(def, item)| {
            let Item::Type(t) = item else { return None };
            let at = ctx.hir.defs[def].span?;
            (ctx.trees.contains_key(&at.module)
                && !ctx.hir.defs[def].is_opaque
                && t.type_params.is_empty())
            .then_some((at, def, t))
        })
        .collect();
    defs.sort_by_cached_key(|(s, ..)| ctx.place(*s));
    for (at, def, t) in defs {
        let Fields::Named(fields) = &t.fields else {
            continue;
        };
        if fields.len() < 3 {
            continue;
        }
        let Some(ctor) = t.ctor.and_then(|d| ctx.types.sigs.get(d)) else {
            continue;
        };
        let Ty::Fn(sig) = &ctor.scheme.ty else {
            continue;
        };
        if fields.len() != sig.params.len() {
            continue;
        }
        let mut key: Vec<_> = fields
            .iter()
            .zip(&sig.params)
            .map(|(f, p)| (f.name.as_str(), p))
            .collect();
        key.sort_by_key(|x| x.0);
        let (other, first) = *shapes.entry(key).or_insert((def, at));
        if first.module != at.module
            && !converted.contains(&(other, def))
            && !converted.contains(&(def, other))
        {
            report.push(EL656, || {
                Finding::lint(EL656, ctx.place(at)).related("same_fields", ctx.place(first))
            });
        }
    }
}
fn combinators(ctx: &Context<'_>, id: ExprId, report: &mut Report) {
    let named =
        |e, module: &[&str], name| ctx.callee(e).is_some_and(|d| ctx.builtin(d, module, name));
    let replacement = match *ctx.kind(id) {
        E::Binary {
            op: BinaryOp::Eq,
            lhs,
            rhs,
        } if checks::integer(ctx, rhs) == Some(0) && named(lhs, &["List"], "length") => {
            "List.is_empty"
        }
        E::Binary {
            op: BinaryOp::Eq,
            lhs,
            rhs,
        } if checks::integer(ctx, rhs) == Some(0) && named(lhs, &["Std", "Array"], "size") => {
            "Array.is_empty"
        }
        _ if named(id, &["List"], "flatten")
            && ctx
                .args(id)
                .is_some_and(|a| a.first().is_some_and(|&e| named(e, &["List"], "map"))) =>
        {
            "List.flat_map"
        }
        _ => return,
    };
    report.push(EL657, || {
        Finding::lint(EL657, ctx.place(ctx.expr_span(id))).message(format!(
            "This combination has a direct standard operation, `{replacement}`."
        ))
    });
}
