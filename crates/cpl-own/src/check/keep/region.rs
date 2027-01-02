//! A lender's or walk's region (R05.7.7): its item borrows what the call lends, held for the body.
use super::{root, Keep, Src, Srcs, Var};
use cpl_ir::ir::{Arg, Mode, Passed, Stmt, Target};
use cpl_ty::ty::{params_in, FnRef, Ty};
use std::collections::BTreeSet;

impl Keep<'_> {
    /// Copying a generic value into a cell copies its nested views too.
    /// At the call, the signature ties the value to the writable slot
    /// either directly or through a lender on a bound (R05.2.4).
    pub(super) fn cell_writes(&mut self, f: &FnRef, args: &[Arg<Ty>], params: &[Ty], site: u32) {
        if !args.iter().any(|a| a.mode() == Mode::Mut)
            || !f.targs.iter().any(crate::lend::has_marks)
        {
            return;
        }
        for (arg, dest) in args.iter().zip(params) {
            let Arg::Lend(p) = arg else { continue };
            let mut slots = BTreeSet::new();
            params_in(dest, &mut slots);
            if let Ty::Param(k) = dest {
                slots.extend(self.b.d.cell_params(f.decl, *k));
            }
            slots.retain(|&i| f.targs.get(i).is_some_and(crate::lend::has_marks));
            for (a, param) in args.iter().zip(params) {
                if a.mode() != Mode::Read {
                    continue;
                }
                let mut read = BTreeSet::new();
                params_in(param, &mut read);
                if slots.is_disjoint(&read) {
                    continue;
                }
                let srcs = match a {
                    Arg::View(q) => self.held(q),
                    Arg::Value(Passed(_, x)) => self.given(x),
                    Arg::Lend(_) => continue,
                };
                self.store_arg(p, a, &srcs, site);
            }
        }
    }

    /// A writable cell can come only from mutable arguments (R05.6.1).
    /// Its key is used to locate it, never retained by the cell.
    fn lender(&self, t: &Target<Ty>, args: &[Arg<Ty>], ty: &Ty) -> (Srcs, Vec<Var>) {
        let from = self
            .decl(t)
            .filter(|&f| self.b.d.declares_lends(f))
            .map(|f| self.b.d.lends(f));
        let keeps = crate::lend::has_marks(ty) || self.b.has_fn(ty);
        let mut srcs = Srcs::new();
        let mut owners = Vec::new();
        for (i, arg) in args.iter().enumerate() {
            let Arg::Lend(p) = arg else { continue };
            if from.as_ref().is_some_and(|indices| !indices.contains(&i)) {
                continue;
            }
            srcs.extend(self.view(p));
            if keeps {
                owners.extend(root(self.b, p));
            }
        }
        (srcs, owners)
    }

    pub(super) fn region(
        &mut self,
        target: &Target<Ty>,
        args: &[Arg<Ty>],
        body: &Vec<Stmt<Ty>>,
        var: usize,
        (lend, bound): (bool, bool),
        site: u32,
    ) {
        self.near = site;
        // The region itself holds these loans until the walk ends.
        for arg in args {
            match arg {
                Arg::Value(Passed(_, x)) => self.expr(x),
                Arg::View(p) | Arg::Lend(p) => self.available(p, site),
            }
        }
        let callee = self.conflicts.effects().direct_touch(Some(target));
        self.call_globals(&callee, site);
        let v = Var::Local(var);
        self.missing.reset(v);
        let walk = self.b.decl_of(target).filter(|f| self.b.d.generator(*f));
        if lend || walk.is_some_and(|f| self.b.d.declares_lends(f) || self.b.d.steers(f)) {
            self.nonowning.insert(var);
        }
        self.born(v, self.depth + 1);
        // A plain item is a copy: it borrows nothing (R05.9.2).
        let ty = &self.f.locals[var];
        let (srcs, owners) = if self.b.plain(ty) && !matches!(ty, Ty::Fn(..)) {
            (Srcs::new(), Vec::new())
        } else if lend {
            self.lender(target, args, ty)
        } else {
            (
                self.yields_lent(target, args).unwrap_or_default(),
                Vec::new(),
            )
        };
        // A temporary walked or lent lives for the whole body, as long as the item does.
        let srcs: Srcs = (srcs.into_iter())
            .map(|s| if s == Src::Temp { Src::Local(var) } else { s })
            .collect();
        if !srcs.is_empty() {
            // A lent item owns nothing (R05.3.8); a lender's cell is a place to write.
            if !lend {
                self.relent.insert(v);
            }
            self.loans.insert(v, self.loan_from_args(srcs, lend, args));
        }
        let walked = self.lent_by(&(0..args.len()).collect(), args);
        let w = self.walk(&walked, (lend, bound), args);
        let cell = lend && self.loans.contains_key(&v);
        if cell {
            self.cells.insert(v, owners);
        }
        let sole = lend && !bound;
        let cells = self.conflicts.open_region(site, callee, args, bound, sole);
        self.walk_body(w, body, v);
        self.conflicts.close_region(cells, sole);
        self.cells.remove(&v);
    }
}
