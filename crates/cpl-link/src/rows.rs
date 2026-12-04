//! A record meeting a row trait by its fields (R08.4.1): each member of the trait is a read
//! or an update of the record at the instance's type, made here instead of called.

use crate::{Env, Linker};
use cpl_base::msg::Msg;
use cpl_ir::ir::*;
use cpl_ir::prog::CTy;
use cpl_ty::intr::Intr;
use cpl_ty::ty::*;

impl Linker<'_> {
    /// `e.v` through a row bound `R: (u: V, v: V, ..)`: a record meets the row trait by its
    /// fields (R08.4.1), so at this instance's record the getter is the read of field `v`.
    pub(crate) fn row_read(
        &mut self,
        t: &Target<Ty>,
        args: &[Arg<CTy>],
        at: Site,
        env: &Env,
    ) -> Option<EK<CTy>> {
        let Target::Trait {
            tr,
            method,
            self_ty,
            ..
        } = t
        else {
            return None;
        };
        if !self.v.decls.row_trait(*tr) {
            return None;
        }
        let CTy::Struct(s, ..) = self.targ(self_ty, env).unlent().clone() else {
            return None;
        };
        let Some(i) = self.v.decls.record_field(s, *method) else {
            let (i, n) = self.v.decls.row_update(s, *tr, *method)?;
            return Some(self.row_update(args, i, n, at));
        };
        let Some(Arg::Value(Expr {
            kind: EK::Copy(p) | EK::Pass(p, ..),
            ..
        })) = args.first()
        else {
            self.errors.push(Msg::internal(format!(
                "a row getter `{}` reads a record that is no place",
                self.v.decls.text(*method)
            )));
            return Some(EK::Intr(Intr::Unset, Vec::new(), at));
        };
        let f = Place::Field(Box::new(self.through_lent(p.clone())), i);
        Some(EK::Copy(self.through_lent(f)))
    }
    /// `p`, or what it lends when it is a lent slot.
    fn through_lent(&self, p: Place) -> Place {
        match matches!(self.place_ty(&p), Some(CTy::Lent(_))) {
            true => Place::Through(Box::new(p)),
            false => p,
        }
    }
    /// `(..r, u: x)` through a row bound: the record `r`'s fields, field `i` of `n` replaced by
    /// `x`. A moved `r` gives up its other fields; a read one copies them (R12.11.4).
    fn row_update(&mut self, args: &[Arg<CTy>], i: usize, n: usize, at: Site) -> EK<CTy> {
        let (Some(Arg::Value(r)), Some(Arg::Value(x))) = (args.first(), args.get(1)) else {
            let msg = Msg::internal("a row update takes a record and a value");
            self.errors.push(msg);
            return EK::Intr(Intr::Unset, Vec::new(), at);
        };
        let (p, moved) = if let EK::Move(p) = &r.kind {
            (p, true)
        } else if let EK::Copy(p) | EK::Pass(p, ..) = &r.kind {
            (p, false)
        } else {
            let msg = Msg::internal("a row update reads a record that is no place");
            self.errors.push(msg);
            return EK::Intr(Intr::Unset, Vec::new(), at);
        };
        let fields = (0..n).map(|k| {
            if k == i {
                return x.clone();
            }
            let f = Place::Field(Box::new(p.clone()), k);
            let ty = self.place_ty(&f).unwrap_or(CTy::Error);
            let kind = if moved { EK::Move(f) } else { EK::Copy(f) };
            Expr { kind, ty, site: at }
        });
        EK::MakeStruct(fields.collect())
    }
}
