//! A lender's or walk's region (R05.7.7): its item borrows what the call lends, held for the body.
use super::{Keep, Src, Srcs, Var};
use crate::shape::Shape;
use cpl_ir::ir::{Arg, Stmt, Target};
use cpl_ty::ty::Ty;

impl Keep<'_> {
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
        self.args(args, &[], false);
        let v = Var::Local(var);
        self.born(v, self.depth + 1);
        // A plain item is a copy: it borrows nothing (R05.9.2).
        let ty = &self.f.locals[var];
        let srcs = if self.b.plain(ty) && !matches!(ty, Ty::Fn(..)) {
            Srcs::new()
        } else if lend {
            self.lender(target, args)
        } else {
            self.yields_lent(target, args).unwrap_or_default()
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
            self.from.insert(v, srcs);
        }
        let walked = self.lent_by(&(0..args.len()).collect(), args);
        let w = self.walk(&walked, (lend, bound), args);
        let cell = lend && self.from.contains_key(&v);
        if cell {
            self.cells.insert(v);
        }
        self.walk_body(w, body);
        self.cells.remove(&v);
    }
}
