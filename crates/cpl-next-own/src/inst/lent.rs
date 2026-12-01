//! What a call's result lends, and what a value passed where it lends leaves it holding.

use super::*;

impl<T: Stage> Walk<'_, T> {
    /// A call whose result lends its first argument: at a literal key it reaches only that cell.
    pub(super) fn cell_call(&self, cs: &[usize]) -> bool {
        let lends_first = |c: &usize| self.lends(*c).contains(&self.p.hidden(*c));
        !cs.is_empty() && cs.iter().all(lends_first)
    }
    /// A declared fn, whose calls follow its signature, never its body (decision 755); a
    /// closure or lambda is part of the body that makes it.
    pub(super) fn declared_fn(&self, i: usize) -> bool {
        let key = self.p.get(i).map(|f| &f.key);
        matches!(key, Some(FuncKey::Decl(_) | FuncKey::Ctx(..)))
    }
    /// What a call to the declared fn `c` does, from its signature: it reads each argument
    /// passed to a plain or `var` parameter and writes each passed to a `mut` one, keeps what
    /// its `var` parameters own (what its result lends is the caller's to keep), and, a generator, holds its arguments
    /// while it runs unless its items are plain at the call (R05.5.3, decision 758). Top-level
    /// state is the main program's body's, so what a fn does to it is read from its body (R05.11).
    pub(super) fn signature_call(
        &self,
        c: usize,
        target: Option<&Target<T>>,
        places: &[Option<Pl>],
        plain: &dyn Fn(&usize) -> bool,
        (fx, other, keeps): (&mut Fx, &mut Fx, &mut BTreeSet<usize>),
    ) {
        let f = self.body(c);
        let own = f.params.iter().enumerate();
        keeps.extend(
            own.filter(|(k, p)| p.1 == Mode::Own && !plain(k))
                .map(|(k, _)| k),
        );
        for (p, q) in f.params.iter().zip(places) {
            let Some(q) = q else { continue };
            match p.1 {
                Mode::Mut => fx.writes.insert(q.clone()),
                Mode::Read | Mode::Own => fx.reads.insert(q.clone()),
            };
        }
        let global = |p: &&Pl| matches!(p.root, Root::Global(_));
        let sum = self.sums.get(&c);
        if let Some(sum) = sum {
            other
                .reads
                .extend(sum.fx.reads.iter().filter(global).cloned());
            other
                .writes
                .extend(sum.fx.writes.iter().filter(global).cloned());
        }
        let items = target.is_some_and(|t| self.p.plain_items(t));
        if f.region.is_some() && !items {
            other.held.extend(places.iter().flatten().cloned());
            other.held.extend(
                sum.into_iter()
                    .flat_map(|s| s.fx.held.iter().filter(global).cloned()),
            );
        }
    }
    pub(super) fn declares_lends(&self, i: usize) -> bool {
        let key = self.p.get(i).map(|f| &f.key);
        matches!(key, Some(FuncKey::Decl(f) | FuncKey::Ctx(f, _)) if self.d.declares_lends(*f))
    }
    /// The arguments an instance's result lends, receiver first, after the domain sizes link
    /// hands it (R05.5.3).
    pub(super) fn lends(&self, i: usize) -> BTreeSet<usize> {
        let Some(FuncKey::Decl(f) | FuncKey::Ctx(f, _)) = self.p.get(i).map(|f| &f.key) else {
            return BTreeSet::new();
        };
        let hidden = self.p.hidden(i);
        self.d.lends(*f).into_iter().map(|k| k + hidden).collect()
    }
    /// The sources a value `v` passed as argument `k` of instance `i`, whose result `e` lends it,
    /// leaves `e` holding: in `out`, or in `cut` where they die with the statement (R07.5.10).
    pub(super) fn lent_value(
        &self,
        e: &Expr<T>,
        i: usize,
        k: usize,
        v: &Expr<T>,
        out: &mut BTreeSet<Pl>,
        cut: &mut BTreeSet<Pl>,
    ) {
        // Only a view cut from a temporary leaves one among what a value holds (R07.5.10): it
        // still dies with its statement.
        for q in self.sources(v) {
            match self.temp(q.root) {
                true => cut.insert(q),
                false => out.insert(q),
            };
        }
        // A binding passed whole where the result lends it is lent: a heap one, or any the
        // signature says `lends` (a fixed-size grid).
        let heap = !self.p.plain(&v.ty) || self.declares_lends(i);
        // A view cut from a temporary holds it (R07.5.10).
        let viewed =
            (k == self.p.hidden(i) && self.receivers.contains(&i)) || self.declares_lends(i);
        // A place passed in to be viewed is read where the call is: it stays, so never moves in.
        let read = if let EK::Copy(p) = &v.kind {
            Some((p, true))
        } else if let (EK::Pass(p, false, _), true) = (&v.kind, viewed) {
            Some((p, false))
        } else {
            None
        };
        if let (Some((p, moves)), true) = (read, heap) {
            let cut_here = (self.pl(p))
                .filter(|q| fresh(&self.b.made, &self.b.spilled, &self.b.lent, q.root))
                .filter(|_| viewed && !self.p.copied(&e.ty));
            // An owned binding read for the last time moves in, with what it borrows (R05.5.3); a
            // temporary a view is cut from does not.
            // A part of one moves out of it the same way.
            if let (Some(q), None, true) = (self.pl(p), &cut_here, moves) {
                let r = q.root;
                if matches!(r, Root::Local(l) if self.last.here.contains(&l))
                    && self.b.decl.contains_key(&r)
                    && !self.borrowed.contains(&r)
                {
                    out.extend(self.b.lent.get(&r).into_iter().flatten().cloned());
                    return;
                }
            }
            // A binding holding a lend owns nothing (R05.3.6): a view of it, or of a part of it,
            // views what it holds.
            let held = (self.pl(p))
                .filter(|_| !moves)
                .filter(|q| self.b.holds.contains(&q.root))
                .and_then(|q| self.b.lent.get(&q.root))
                .filter(|h| !h.is_empty());
            if let Some(h) = held {
                out.extend(h.iter().cloned());
                return;
            }
            out.extend(self.lent_pl(p));
            cut.extend(cut_here);
        }
    }
    /// Whether `e`'s value is storage a call made, not a lend.
    pub(super) fn makes(&self, e: &Expr<T>) -> bool {
        if let EK::Call(t, ..) = &e.kind {
            (self.p.direct(t))
                .is_some_and(|i| !self.declares_lends(i) && !self.literals.contains(&i))
        } else if let EK::Copy(p) = &e.kind {
            (self.pl(p)).is_some_and(|q| q.path.is_empty() && self.b.made.contains(&q.root))
        } else {
            false
        }
    }
    /// What `e` holds, written to `q`; a binding given a lent value whole re-lends it and owns
    /// nothing (R05.3.6).
    pub(super) fn sources_into(&mut self, q: &Pl, e: &Expr<T>) -> BTreeSet<Pl> {
        let src = self.sources(e);
        if q.path.is_empty() {
            match !src.is_empty() {
                true => self.b.holds.insert(q.root),
                false => self.b.holds.remove(&q.root),
            };
        }
        src
    }
}
