//! The stages after the front end, each a query's answer for a build (core-plan.md M): link,
//! ownership lowering, canonicalization, and optimization with its verification.

use crate::{canonical, diag, dump, inst, ir, tables, Build, Compiled, Db, Diag, FileId};
use crate::{Limits, Stage};
use std::sync::Arc;

#[cfg(test)]
mod differential_tests;

/// A program linked and verified, with the front end the stages after it read: the `link`
/// query's answer.
pub(crate) struct Linkage {
    ctx: crate::linked::LinkCtx,
    events: bool,
    prog: inst::Program,
    found: crate::Found,
    root: FileId,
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
    prog: Arc<inst::Program>,
    canon: Arc<Vec<ir::Func<inst::CTy>>>,
}

/// `es` placed in `root`'s files: only a build that fails reads where its messages are.
fn said(db: &Db, root: &FileId, es: &[diag::Msg]) -> Vec<Diag> {
    let loaded = crate::front::load(db, root);
    (es.iter())
        .map(|e| Diag::new(Stage::Link, e, &loaded))
        .collect()
}

/// Every layer through link and ownership lowering, or every diagnostic that stops it.
pub(crate) fn link(
    db: &Db,
    root: &FileId,
    events: bool,
    build: &Build,
) -> Result<Linkage, Vec<Diag>> {
    let found = crate::found::found(db, root, build, Some(events));
    let mut f = found.map_err(|e| vec![Diag::internal(&e)])?;
    // A program links only where no layer said anything.
    let Some(prog) = f.linked.take() else {
        return Err(crate::found::placed(db, root, f).diags);
    };
    let items: &dyn cpl_items::views::Items = &*f.d;
    cpl_ir::order::sort_in(&mut f.reach, items);
    Ok(Linkage {
        ctx: crate::linked::LinkCtx::Program(root.clone(), build.checking()),
        events,
        prog,
        found: f,
        root: root.clone(),
    })
}

/// `prog` lowered by `own::lower` and verified, unless link already rejected it: a program
/// link rejected can be partial (it stops at an instantiation that does not end), so there is
/// nothing sound to lower (ownership was decided before link).
pub(crate) fn own_lowered(
    db: &Db,
    ctx: &crate::linked::LinkCtx,
    prog: &mut inst::Program,
    events: bool,
) {
    if prog.errors.is_empty() && prog.growth.is_empty() {
        if events {
            cpl_own::lower(prog);
        } else if let Err(e) = crate::linked::lower::lower(db, ctx, prog) {
            prog.errors.push(diag::Msg::internal(e.to_string()));
            return;
        }
        (prog.errors).extend(cpl_ir::verify::instances(
            &prog.insts,
            cpl_ir::verify::Stage::Raw,
            &prog.globals,
        ));
    }
}

/// `link`'s program lowered by ownership.
pub(crate) fn owned(db: &Db, link: Arc<Linkage>) -> Owned {
    let mut prog = link.prog.clone();
    own_lowered(db, &link.ctx, &mut prog, link.events);
    Owned { link, prog }
}

/// `owned`'s program canonicalized; `events` adds the semantic events first.
pub(crate) fn canonicalized(db: &Db, o: &Owned, events: bool) -> Result<Canonical, Vec<Diag>> {
    let (link, mut prog) = (o.link.clone(), o.prog.clone());
    let d = &link.found.d;
    let canon = if events {
        canonical(&**d, &**d, &mut prog, events)
    } else {
        crate::linked::canon::assemble(db, &link.ctx, &mut prog)
    }
    .map_err(|es| said(db, &link.root, &es))?;
    Ok(Canonical {
        link,
        prog: Arc::new(prog),
        canon: Arc::new(canon),
    })
}

/// The canonical program optimized and verified; `opt_limit` runs only the optimizer's first N
/// transforms.
pub(crate) fn optimized(
    db: &Db,
    c: &Canonical,
    build: &Build,
    opt_limit: Option<usize>,
) -> Result<Compiled, Vec<Diag>> {
    let (f, prog, canon) = (&c.link.found, &c.prog, &c.canon);
    let labels = std::sync::OnceLock::new();
    let label = |i: usize| labels.get_or_init(|| dump::inst_labels(prog, &f.d))[i].clone();
    let (opt, proved, faults) = if c.link.events
        || opt_limit.is_some()
        || db
            .log()
            .wants(cpl_base::log::Topic::Opt, cpl_base::log::Level::Debug)
    {
        cpl_opt::optimize(canon, prog, db.log(), &label, opt_limit)
    } else {
        crate::linked::opt::assemble(db, &c.link.ctx, prog, canon, &label)
            .map_err(|e| said(db, &c.link.root, &[*e]))?
    };
    let transforms = canon.len() * cpl_opt::PASSES.len();
    let last_transform = (opt_limit.filter(|&n| n > 0))
        .map(|n| cpl_opt::transform(n.min(transforms).max(1) - 1))
        .filter(|&(i, _)| i < canon.len())
        .map(|(i, pass)| format!("{}:{pass}", label(i)));
    {
        use cpl_ir::verify::{instances, Stage};
        let mut bad = instances(canon, Stage::Canonical, &prog.globals);
        bad.extend(faults.into_iter().map(diag::Msg::internal));
        if !bad.is_empty() {
            return Err(said(db, &c.link.root, &bad));
        }
    }
    let items: &dyn cpl_items::views::Items = &*f.d;
    Ok(Compiled {
        checks: build.checks,
        tables: tables(prog, items),
        prog: prog.clone(),
        lines: Vec::new(),
        spans: Vec::new(),
        libs: Vec::new(),
        canon: canon.clone(),
        opt: Arc::new(opt),
        prepared: Default::default(),
        proved,
        limits: Limits::of(build.judge.as_ref()),
        transforms,
        last_transform,
        reach: f.reach.clone(),
    })
}

/// `c` with the line and span of the user's file each origin is at: the one step after
/// `optimized` that reads the load, so an edit that only moves items optimizes nothing again.
pub(crate) fn placed_lines(db: &Db, root: &FileId, c: &mut Compiled) {
    let loaded = crate::front::load(db, root);
    let (mut lines, mut spans, mut libs) = (Vec::new(), Vec::new(), Vec::new());
    // Origins come item by item: each item's text and start are looked up once.
    let mut item: Option<(&cpl_base::ids::ItemId, &cpl_items::modules::Text, u32)> = None;
    for o in &c.prog.origins {
        if *o.item.module != *cpl_base::ids::PROGRAM {
            let t = loaded.text_of(o);
            let file = cpl_items::modules::std_path(&o.item.module);
            libs.push(Some((file, t.line_col(t.span(o).start).0)));
            lines.push(0);
            spans.push(None);
            continue;
        }
        libs.push(None);
        let (text, start) = match item.filter(|(i, ..)| *i == &o.item) {
            Some((_, t, s)) => (t, s),
            None => {
                let t = loaded.text_of(o);
                let s = t.span(&o.item.at(cpl_diag::Span::new(0, 0))).start;
                item = Some((&o.item, t, s));
                (t, s)
            }
        };
        let at = cpl_diag::Span::new(start + o.span.start, start + o.span.end);
        lines.push(text.line_col(at.start).0);
        spans.push(Some(at));
    }
    (c.lines, c.spans, c.libs) = (lines, spans, libs);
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
    let c = canonicalized(db, &owned(db, Arc::new(l)), events)?;
    let mut o = optimized(db, &c, build, opt_limit)?;
    placed_lines(db, root, &mut o);
    Ok(o)
}
