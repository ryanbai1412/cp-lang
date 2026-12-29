//! Which use decided each local's type, as `log` events (signals.md 4.2): `check=debug@FN`
//! shows `check.local` for each local of FN whose type was inferred, with the type and the
//! expression whose check solved it (`by`). Recorded only while that log is on.

use super::*;
use cpl_base::log::{Level, Topic};
use std::collections::BTreeMap;

/// The outermost expression being checked, and the one that solved each type variable: a
/// statement's whole expression says more than the literal inside it that met the type.
#[derive(Default)]
pub(super) struct Decided {
    depth: usize,
    at: Option<String>,
    by: BTreeMap<usize, String>,
}

impl Decided {
    /// Forgets the use that decided `v`, noted by a discarded trial.
    pub(super) fn forget(&mut self, v: usize) {
        self.by.remove(&v);
    }
}

/// How much of a deciding expression an event shows.
const SHOWN: usize = 80;

impl Infer<'_> {
    /// The log of the body being checked, by its fn's name (`main` at the top level).
    pub(super) fn body_log(&self) -> cpl_base::log::Log<'_> {
        let name = self
            .b
            .decl
            .map_or("main", |f| self.items.f(f).name.as_str());
        self.log.at(name)
    }
    fn decides(&self) -> bool {
        self.log.wants(Topic::Check, Level::Debug) && self.body_log().on(Topic::Check, Level::Debug)
    }
    /// Marks `e` as being checked, as the deciding expression when it is the outermost.
    pub(super) fn deciding(&mut self, e: &next::Expr) {
        if !self.decides() {
            return;
        }
        self.b.once.decided.depth += 1;
        if self.b.once.decided.depth > 1 {
            return;
        }
        let text = e.syntax().text().to_string();
        let shown: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let shown = match shown.char_indices().nth(SHOWN) {
            Some((i, _)) => format!("{}..", &shown[..i]),
            None => shown,
        };
        self.b.once.decided.at = Some(shown);
    }
    pub(super) fn decided(&mut self) {
        if self.decides() {
            let d = &mut self.b.once.decided;
            d.depth = d.depth.saturating_sub(1);
            if d.depth == 0 {
                d.at = None;
            }
        }
    }
    /// Notes that the expression being checked solved variable `v`.
    pub(super) fn solved(&mut self, v: usize) {
        if let Some(at) = &self.b.once.decided.at {
            if let std::collections::btree_map::Entry::Vacant(e) = self.b.once.decided.by.entry(v) {
                e.insert(at.clone());
                if self.b.solver.trials > 0 {
                    self.b.solver.undo.push(super::solver::Undo::Decided(v));
                }
            }
        }
    }
    /// A `check.local` event for each named local whose type, as bound, was left open for a
    /// later use to decide (`var q = []`), naming the use that decided it.
    pub(super) fn report_decided(&mut self, locals: &[Local]) {
        if !self.decides() {
            return;
        }
        for l in locals.iter().filter(|l| !l.synthetic && !l.temp) {
            let Some(v) = first_var(&l.ty) else { continue };
            let by = self.decider(v);
            let ty = self.show(&self.zonk(&l.ty));
            let log = self.body_log();
            cpl_base::ev!(
                log,
                Check,
                Debug,
                "local",
                name = &*l.name,
                ty = ty,
                by = by
            );
        }
    }
    /// A named local whose final type holds an error that no diagnostic of its body explains
    /// is a checker bug, said at its `let` rather than as a link error far away (fuzz seed 76:
    /// `List(List(xs))` left its items an error).
    pub(super) fn unexplained_errors(&mut self, locals: &[Local]) {
        if self.sink.body_said() {
            return;
        }
        let bad = locals.iter().filter(|l| !l.synthetic && !l.temp);
        // An error the parser caused, or another item or layer said or left open, is that
        // item's to explain; one this body said and then dropped, or never said, is a checker bug.
        let unexplained = |c: Cause| match c {
            Cause::Said(d) => d.layer == Layer::Body && d.item == self.b.item,
            Cause::Unobserved(at) => at.item == self.b.item,
            Cause::Parse(_) => false,
        };
        let Some(l) = (bad.into_iter()).find(|l| self.error_cause(&l.ty).is_some_and(unexplained))
        else {
            return;
        };
        // A local's type nothing fixed asks for it (check.md 4.2), as `let x = read()` does.
        if let Some(Cause::Unobserved(at)) = self.error_cause(&l.ty) {
            match self.open_kind(&at) {
                Some(VarKind::TypeArg(Generic::Fn(f), k)) => {
                    self.unfixed_targ(at, f, k);
                    return;
                }
                Some(VarKind::Element) => {
                    self.unfixed_items(at);
                    return;
                }
                Some(VarKind::TypeArg(..) | VarKind::Param | VarKind::Lambda) => {}
                Some(VarKind::Hole | VarKind::Diverges) | None => {}
            }
        }
        let what = format!(
            "`{}`'s type `{}` holds an error no diagnostic explains",
            l.name,
            self.show(&l.ty)
        );
        let log = self.body_log();
        cpl_base::ev!(
            log,
            Check,
            Debug,
            "unexplained",
            name = &*l.name,
            ty = self.show(&l.ty),
            cause = format!("{:?}", self.error_cause(&l.ty))
        );
        let at = (l.let_at.clone()).unwrap_or_else(|| self.b.item.at(Span::new(0, 0)));
        self.sink.say(Msg::at(at, Msg::internal(what)));
    }
    /// `unexplained_errors` for the top level, over the globals of the `let`s this run `ran`:
    /// a constant's run and a tool build's left-out lines fill none of the others. A binding
    /// inside top-level code (a block's `let`, a lambda's parameter, a default's `v => false`)
    /// is made only by checking that code, so each is kept.
    pub(super) fn unexplained_top(&mut self, globals: &[Local], ran: &dyn Fn(&ItemId) -> bool) {
        let lets = (self.tops.top_keys.iter().zip(&self.tops.top_slots))
            .filter(|((item, ..), _)| ran(item))
            .filter_map(|(_, &g)| globals.get(g));
        let inner = globals.iter().filter(|l| !l.top);
        let kept: Vec<Local> = lets.chain(inner).cloned().collect();
        self.unexplained_errors(&kept);
    }
    /// The expression that solved `v` to a type, past the variables it was solved to.
    fn decider(&self, mut v: usize) -> String {
        while !self.b.solver.tys.foreign(v) {
            let Some(Ty::Var(w)) = &self.b.solver.tys[v].solved else {
                break;
            };
            v = *w;
        }
        self.b.once.decided.by.get(&v).cloned().unwrap_or_default()
    }
}

/// The first type variable written in `t`, outermost and leftmost first.
fn first_var(t: &Ty) -> Option<usize> {
    match t {
        Ty::Var(v) => Some(*v),
        Ty::Raw(e) | Ty::Ref(e) | Ty::Lent(e) | Ty::Mut(e) | Ty::Lends(e) | Ty::RangeTo(e, ..) => {
            first_var(e)
        }
        Ty::Struct(_, ts, _) => ts.iter().find_map(first_var),
        Ty::Fn(ps, r, _) => ps.iter().find_map(first_var).or_else(|| first_var(r)),
        Ty::Int
        | Ty::Range(..)
        | Ty::RangeOf(_)
        | Ty::AnyRange(_)
        | Ty::RangeEnds { .. }
        | Ty::Const(_)
        | Ty::Bool
        | Ty::Char
        | Ty::U64
        | Ty::I128
        | Ty::F64
        | Ty::Unit
        | Ty::Clo(_)
        | Ty::Param(_)
        | Ty::Field(..)
        | Ty::Walked(..)
        | Ty::Dom(_)
        | Ty::Error(_)
        | Ty::Hole => None,
    }
}
