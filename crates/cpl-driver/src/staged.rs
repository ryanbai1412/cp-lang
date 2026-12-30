//! The stages after the front end, each a query's answer for a build (core-plan.md M): link,
//! ownership lowering, canonicalization, and optimization with its verification.

use crate::{canonical, diag, dump, inst, ir, tables, Build, Compiled, Db, Diag, FileId, Front};
use crate::{Limits, Stage};
use std::sync::Arc;

/// A program linked and verified, with the front end the stages after it read: the `link`
/// query's answer.
pub(crate) struct Linkage {
    prog: inst::Program,
    front: Front,
}

/// A linked program lowered by ownership: the `own_lower` query's answer.
pub(crate) struct Owned {
    link: Arc<Linkage>,
    prog: inst::Program,
}

/// A program lowered by ownership and canonicalized, events added where its key asks: the
/// `canonical` query's answer.
pub(crate) struct Canonical {
    link: Arc<Linkage>,
    prog: inst::Program,
    canon: Vec<ir::Func<inst::CTy>>,
}

fn said(es: &[diag::Msg], f: &Front) -> Vec<Diag> {
    (es.iter())
        .map(|e| Diag::new(Stage::Link, e, &f.loaded))
        .collect()
}

/// Every layer through link and ownership lowering, or every diagnostic that stops it.
pub(crate) fn link(
    db: &Db,
    root: &FileId,
    events: bool,
    build: &Build,
) -> Result<Linkage, Vec<Diag>> {
    let mut f =
        crate::front(db, root, build, Some(events)).map_err(|e| vec![Diag::internal(&e)])?;
    let Some(prog) = f.linked.take() else {
        return Err(f.diags);
    };
    if !f.diags.is_empty() {
        return Err(f.diags);
    }
    let items: &dyn cpl_items::views::Items = &*f.d;
    cpl_ir::order::sort_in(&mut f.reach, items);
    Ok(Linkage { prog, front: f })
}

/// `prog` lowered by `own::lower` and verified, unless link already rejected it: a program
/// link rejected can be partial (it stops at an instantiation that does not end), so there is
/// nothing sound to lower (ownership was decided before link).
pub(crate) fn own_lowered(prog: &mut inst::Program) {
    if prog.errors.is_empty() {
        cpl_own::lower(prog);
        (prog.errors).extend(cpl_ir::verify::instances(
            &prog.insts,
            cpl_ir::verify::Stage::Raw,
            &prog.globals,
        ));
    }
}

/// `link`'s program lowered by ownership.
pub(crate) fn owned(link: Arc<Linkage>) -> Owned {
    let mut prog = link.prog.clone();
    own_lowered(&mut prog);
    Owned { link, prog }
}

/// `owned`'s program canonicalized; `events` adds the semantic events first.
pub(crate) fn canonicalized(o: &Owned, events: bool) -> Result<Canonical, Vec<Diag>> {
    let (link, mut prog) = (o.link.clone(), o.prog.clone());
    let f = &link.front;
    let canon = canonical(&*f.d, &*f.d, &mut prog, events).map_err(|es| said(&es, f))?;
    Ok(Canonical { link, prog, canon })
}

/// The canonical program optimized and verified; `opt_limit` runs only the optimizer's first N
/// transforms.
pub(crate) fn optimized(
    db: &Db,
    c: &Canonical,
    build: &Build,
    opt_limit: Option<usize>,
) -> Result<Compiled, Vec<Diag>> {
    let (f, prog, canon) = (&c.link.front, &c.prog, &c.canon);
    let labels = std::sync::OnceLock::new();
    let label = |i: usize| labels.get_or_init(|| dump::inst_labels(prog, &f.d))[i].clone();
    let (opt, proved) = cpl_opt::optimize(canon, prog, db.log(), &label, opt_limit);
    let transforms = canon.len() * cpl_opt::PASSES.len();
    let last_transform = (opt_limit.filter(|&n| n > 0))
        .map(|n| cpl_opt::transform(n.min(transforms).max(1) - 1))
        .filter(|&(i, _)| i < canon.len())
        .map(|(i, pass)| format!("{}:{pass}", label(i)));
    {
        use cpl_ir::verify::{accounted, instances, Stage};
        let g = &prog.globals;
        let mut bad = instances(canon, Stage::Canonical, g);
        bad.extend(instances(&opt, Stage::Optimized, g));
        bad.extend(
            (canon.iter().zip(&opt).enumerate())
                .flat_map(|(i, (c, o))| accounted(i, c, o, &proved))
                .map(diag::Msg::internal),
        );
        if !bad.is_empty() {
            return Err(said(&bad, f));
        }
    }
    let lines = (prog.origins.iter())
        .map(|o| f.loaded.program_line(o))
        .collect();
    let spans = (prog.origins.iter())
        .map(|o| f.loaded.program_span(o))
        .collect();
    let items: &dyn cpl_items::views::Items = &*f.d;
    Ok(Compiled {
        tables: tables(prog, items),
        prog: prog.clone(),
        lines,
        spans,
        canon: canon.clone(),
        opt,
        proved,
        limits: Limits::of(build.judge.as_ref()),
        transforms,
        last_transform,
        reach: f.reach.clone(),
    })
}

/// `link`, `owned`, `canonicalized` and `optimized` in one go, outside the queries that keep each.
#[cfg(test)]
pub(crate) fn compile(
    db: &Db,
    root: &FileId,
    events: bool,
    build: &Build,
    opt_limit: Option<usize>,
) -> Result<Compiled, Vec<Diag>> {
    let l = link(db, root, events, build)?;
    let c = canonicalized(&owned(Arc::new(l)), events)?;
    optimized(db, &c, build, opt_limit)
}
