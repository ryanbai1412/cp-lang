//! R05.3.5–6. A read parameter stays with the caller for the whole
//! call. Bindings that only ever read it or its parts share that storage.
use cpl_ir::ir::{Func, Mode, Place, Stmt, EK};
use cpl_ty::ty::Ty;

pub(super) struct Bindings {
    /// Reads of each local, including reads through fields and payloads.
    readers: Vec<Vec<usize>>,
    /// One owning definition requires an owning slot on every path.
    owned: Vec<bool>,
}

impl Bindings {
    pub(super) fn new(count: usize) -> Self {
        Self {
            readers: vec![Vec::new(); count],
            owned: vec![false; count],
        }
    }

    pub(super) fn observe(&mut self, stmt: &Stmt<Ty>) {
        // A region item can be replaced between turns.
        if let Stmt::Region { var, .. } = stmt {
            self.owned[*var] = true;
        }
        let (Stmt::Let(dest, e) | Stmt::Assign(Place::Local(dest), e)) = stmt else {
            return;
        };
        if let EK::Copy(place) = &e.kind {
            // Stop at indirections. A read through a pointer or an index
            // needs a separate proof that its referent stays live.
            let mut base = place;
            while let Place::Field(parent, _) | Place::Variant(parent, _) = base {
                base = parent;
            }
            if let Place::Local(source) = base {
                self.readers[*source].push(*dest);
                return;
            }
        }
        self.owned[*dest] = true;
    }

    pub(super) fn mark(mut self, f: &mut Func<Ty>) {
        for (i, &(l, mode)) in f.params.iter().enumerate() {
            if i < f.n_captures || mode != Mode::Read {
                self.owned[l] = true;
            }
        }
        // A closure keeps its captures after this statement, and a move
        // hands the slot's value away. Both need a value the slot owns.
        let owned = &mut self.owned;
        let mut keep = |kind: &EK<Ty>| {
            if let EK::Copy(place) | EK::Move(place) = kind {
                if let Some(l) = place.root().local() {
                    owned[l] = true;
                }
            }
        };
        cpl_ir::ir::visit_exprs(&f.body, &mut |e| {
            if let EK::MakeClosure(captures) = &e.kind {
                captures.iter().for_each(|c| keep(&c.kind));
            } else if let EK::Move(_) = &e.kind {
                keep(&e.kind);
            }
        });
        // Propagate ownership along reads, including loop back edges.
        // Each slot enters the worklist at most once.
        let mut work: Vec<_> = (0..self.owned.len()).filter(|&l| self.owned[l]).collect();
        while let Some(source) = work.pop() {
            for &dest in &self.readers[source] {
                if !self.owned[dest] {
                    self.owned[dest] = true;
                    work.push(dest);
                }
            }
        }
        f.lent = f.locals.iter().map(|t| matches!(t, Ty::Lent(_))).collect();
        for dest in self.readers.into_iter().flatten() {
            if !self.owned[dest] {
                f.lent[dest] = true;
            }
        }
    }
}
