//! Closures a body makes: what each capture points at, and which move in (decision 759).
use super::Walk;
use crate::shape::Stage;
use crate::{Pl, Root};
use cpl_next_ir::ir::{Expr, Place, EK};
use std::collections::BTreeSet;

impl<T: Stage> Walk<'_, T> {
    /// Binds `r` to `e`; if `e` is a closure, records its captures and returns the file
    /// body's bindings it reaches as globals (R05.10.2).
    pub(super) fn closure_bound(&mut self, r: Root, e: &Expr<T>) -> BTreeSet<Pl> {
        let Some(mut c) = self.closure_caps(e) else {
            return BTreeSet::new();
        };
        // A capture moved in is the closure's own: a call through it touches the closure.
        let own = match r {
            Root::Local(l) => Place::Local(l),
            Root::Global(g) => Place::Global(g),
        };
        for (p, moved) in c.1.iter_mut().zip(self.moved_caps(e)) {
            if moved {
                *p = own.clone();
            }
        }
        let mut uses = BTreeSet::new();
        if let (true, Some(sum)) = (self.cur == self.p.main(), self.sums.get(&c.0)) {
            let g = |p: &&Pl| matches!(p.root, Root::Global(_));
            uses.extend(sum.fx.reads.iter().chain(&sum.fx.writes).filter(g).cloned());
        }
        self.b.caps.insert(r, c);
        uses
    }
    /// Per capture of the closure `e` makes, whether it moves in (decision 759).
    fn moved_caps(&self, e: &Expr<T>) -> Vec<bool> {
        let Some(EK::MakeClosure(xs)) = self.made_closure(e).map(|c| &c.kind) else {
            return Vec::new();
        };
        xs.iter().map(|x| self.moved_capture(x).is_some()).collect()
    }
    /// The closure `e` makes, through a widening or the generator value holding it (R07.6.2).
    fn made_closure<'e>(&self, e: &'e Expr<T>) -> Option<&'e Expr<T>> {
        if let EK::Inject(x) | EK::Widen(x) = &e.kind {
            return self.made_closure(x);
        }
        if let (EK::MakeStruct(xs), true) = (&e.kind, self.walks(&e.ty)) {
            return self.made_closure(xs.first()?);
        }
        matches!(e.kind, EK::MakeClosure(_)).then_some(e)
    }
    pub(super) fn closure_caps(&self, e: &Expr<T>) -> Option<(usize, Vec<Place<T>>)> {
        let c = self.made_closure(e)?;
        let EK::MakeClosure(xs) = &c.kind else {
            return None;
        };
        let i = self.p.closure(&c.ty)?;
        let caps = (xs.iter())
            .map(|x| {
                let (EK::AddrOf(p) | EK::Copy(p) | EK::Lent(p)) = &x.kind else {
                    return None;
                };
                Some(p.clone())
            })
            .collect::<Option<Vec<_>>>()?;
        Some((i, caps))
    }
    /// A capture made at its local's last use, and only read, moves in (decision 759).
    pub(super) fn moved_capture(&self, x: &Expr<T>) -> Option<usize> {
        // lend.rs decided which captures move in (decision 759): those it left a copy.
        let EK::Copy(Place::Local(l)) = &x.kind else {
            return None;
        };
        let r = Root::Local(*l);
        let owned = self.b.decl.contains_key(&r) && !self.borrowed.contains(&r);
        (owned && self.last.here.contains(l)).then_some(*l)
    }
}
