//! The front end of a build, every layer through link: each message where it was said
//! (`found`), or placed in its file (`front`). Link reads only the first, so an edit that
//! moves items and changes none links nothing again.
use super::*;
use cpl_base::log::Topic;
use cpl_db::db::{Computing, Query};
use cpl_items::views::Items;

/// `parsed_clean(root)`: whether every file the program loads parsed with no error, cut off
/// by value, so what reads it need not read the load.
pub(crate) struct ParsedClean;
impl Query for ParsedClean {
    type Key = FileId;
    type Value = bool;
    const NAME: &'static str = "parsed_clean";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, root: &FileId) -> Result<bool, DbError> {
        Ok(crate::front::load(db, root).errors.is_empty())
    }
}

/// `judge` is the judge the snapshot is built for; it is the tool's to resolve (contract 0).
/// `link` asks for the program linked where it checked clean, with events or not.
pub(crate) fn front(
    db: &Db,
    root: &FileId,
    build: &Build,
    link: Option<bool>,
) -> Result<Front, DbError> {
    Ok(placed(db, root, found(db, root, build, link)?))
}

/// `f` with each message placed in its file. What the parser could not read is checked as
/// error nodes; a later layer says nothing on what the parser rejected.
pub(crate) fn placed(db: &Db, root: &FileId, f: Found) -> Front {
    let loaded = crate::front::load(db, root);
    let rejected: Vec<SourceId> = (loaded.poisoned.iter().cloned())
        .chain(loaded.errors.iter().filter_map(|m| m.at.clone()))
        .collect();
    let mut out = said::staged(Stage::Syntax, &loaded.errors, &loaded, &rejected);
    for (stage, es) in &f.said {
        out.extend(said::staged(*stage, es, &loaded, &rejected));
    }
    out.sort_by_key(Diag::order);
    Front {
        loaded,
        found: f,
        diags: out,
    }
}

/// Every layer through link, as [`front`], each message where it was said.
pub(crate) fn found(
    db: &Db,
    root: &FileId,
    build: &Build,
    link: Option<bool>,
) -> Result<Found, DbError> {
    let (judge, set) = (build.judge.clone(), build.roots);
    let build = &build.checking();
    let parsed = db.get::<ParsedClean>(root)?;
    let mut out: Vec<(Stage, Vec<diag::Msg>)> = Vec::new();
    // `std` is the db's own `StdLib`, which `decls` reads: decls reads no query that reads it.
    let d = db.get::<linked::Declared>(root)?.0;
    out.push((Stage::Decls, d.errors.to_vec()));
    let keyed = linked::DbKeyed::program(db, root, build);
    let values = keyed.values();
    let t = db.get::<linked::Top>(&(root.clone(), build.typing()))?.0;
    let top_said = t.said(judge.as_ref());
    out.push((Stage::Check, top_said.clone()));
    let top_decided = check::top_decided(&keyed, &t.typed.calls);
    out.push((Stage::Check, top_decided.to_vec()));
    let top = db
        .get::<linked::MarkedTop>(&(root.clone(), build.clone()))?
        .0;
    out.push((Stage::Lower, top.errors.to_vec()));
    let reached = Reached::program(&keyed, build, &*d, root)?;
    let mut s = Saying {
        roots: top.funcs.iter().map(|f| f.key.clone()).collect(),
        asks: t.copies.iter().map(|c| c.copy()).collect(),
        ..Saying::default()
    };
    // Each body of the program's own fns and of the library fns a mark search traces is answered
    // and said, linked or not.
    let alone: Vec<ty::FnId> = (d.fns.ids())
        .filter(|&id| d.of_program(d.f(id).module) || MarkSearches::traces(&*d, id))
        .filter(|&id| answered_alone(&*d, id))
        .collect();
    keyed.check_bodies(build, &alone);
    for &id in &alone {
        if keyed.body_answer(build, id).is_some() {
            s.body(&reached, ir::FuncKey::Decl(id));
        }
    }
    s.copies(&reached);
    let Said { checked, lowered } = std::mem::take(&mut s.said);
    out.push((Stage::Check, checked.to_vec()));
    out.push((Stage::Lower, lowered.to_vec()));
    let scope = linked::Scope::Program(root.clone());
    let lends = db.get::<linked::OwnCheck>(&(scope, build.clone(), true))?;
    let lent: Vec<diag::Msg> = lends.0.errors.values().flatten().cloned().collect();
    out.push((Stage::Own, lent.to_vec()));
    let clean = parsed && top_said.is_empty() && d.errors.is_empty();
    let clean = clean && top_decided.is_empty();
    let clean = clean && checked.is_empty() && lowered.is_empty() && lent.is_empty();
    let (linked, reach) = if let Some(events) = link.filter(|_| clean) {
        let trace = cpl_items::views::Marks::role_fns(&*d, decls::Role::Trace);
        let (prog, all) = reached.build(trace, &values, &s.roots, set, events);
        let fresh: Vec<&ir::FuncKey> = (all.iter()).filter(|k| !s.keys.contains(k)).collect();
        for r in &fresh {
            s.said.take(reached.said(r));
        }
        s.written
            .extend(linked_bodies(&reached, &fresh).map(|(_, f)| f));
        let Said { checked, lowered } = s.said;
        out.push((Stage::Check, checked.to_vec()));
        out.push((Stage::Lower, lowered.to_vec()));
        let sound = checked.is_empty() && lowered.is_empty();
        (sound.then_some(prog), all)
    } else {
        (None, Vec::new())
    };
    Ok(Found {
        d,
        top,
        written: s.written,
        said: out,
        linked,
        reach,
    })
}

/// What the bodies answered so far said, the keys they were said under, the fns they wrote,
/// and the fns link starts from.
#[derive(Default)]
struct Saying {
    said: Said,
    keys: std::collections::BTreeSet<ir::FuncKey>,
    written: Vec<ir::Func<ty::Ty>>,
    roots: Vec<ir::FuncKey>,
    /// The context copies the top level and the bodies said ask for.
    asks: std::collections::BTreeSet<(ty::FnId, u64)>,
}

impl Saying {
    /// The body `k` names, said and written.
    fn body(&mut self, reached: &Reached<'_>, k: ir::FuncKey) {
        if let Some(r) = inst::Reachable::body(reached, &k) {
            self.roots.extend(r.funcs.iter().map(|f| f.key.clone()));
            self.written.extend(r.funcs.iter().cloned());
        }
        self.said.take(reached.said(&k));
        self.asks.extend(reached.asks_of(&k));
        self.keys.insert(k);
    }

    /// Each context copy of the fns said the top level or their bodies ask for, and each one
    /// those copies ask for in turn.
    fn copies(&mut self, reached: &Reached<'_>) {
        loop {
            let mut asked: Vec<_> = self.asks.iter().copied().collect();
            asked.sort_by_key(|(g, c)| (Items::fn_place(reached.items, *g), *c));
            let fresh: Vec<ir::FuncKey> = (asked.into_iter())
                .filter(|(g, _)| self.keys.contains(&ir::FuncKey::Decl(*g)))
                .map(|(g, c)| ir::FuncKey::Ctx(g, c))
                .filter(|k| !self.keys.contains(k))
                .collect();
            if fresh.is_empty() {
                break;
            }
            for k in fresh {
                self.body(reached, k);
            }
        }
    }
}

/// Link's roots: the bodies `fns` given, every global, and the fns a run may start in besides
/// main, which `set` names: none, or a session's every fn (`RootSet::Callable`).
pub(crate) fn roots(
    fns: &[ir::FuncKey],
    globals: usize,
    set: cpl_base::build::RootSet,
) -> inst::Roots {
    inst::Roots {
        fns: fns.to_vec(),
        globals: (0..globals).map(cpl_ir::whole::GlobalId).collect(),
        called: match set {
            cpl_base::build::RootSet::Main => Vec::new(),
            cpl_base::build::RootSet::Callable => fns.to_vec(),
        },
    }
}
