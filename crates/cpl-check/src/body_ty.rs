//! A type written in a body, read against the fn's generics and its run-time axes.
use super::*;

impl Infer<'_> {
    pub(super) fn body_ty(&mut self, t: &next::Type, out: &mut Vec<TStmt>) -> Ty {
        self.body_ty_open(t, &[], out, false)
    }
    /// `t` read with `holes` as type parameters past the fn's own, each then a fresh variable
    /// for the checker to infer.
    /// With `arg`, `t` is a written type argument, and a literal or a `const` is that value.
    pub(super) fn body_ty_open(
        &mut self,
        t: &next::Type,
        holes: &[String],
        out: &mut Vec<TStmt>,
        arg: bool,
    ) -> Ty {
        self.body_ty_in(t, holes, out, arg, false)
    }
    /// With `open`, `t` is a drawn type: each owned parameter a struct leaves out is a variable
    /// the draw's result solves, as `Rooted<V>` of `gen<Rooted<V>>()` (R06.4.3).
    pub(super) fn body_ty_in(
        &mut self,
        t: &next::Type,
        holes: &[String],
        out: &mut Vec<TStmt>,
        arg: bool,
        open: bool,
    ) -> Ty {
        let span = self.at(t);
        let axes = self.name_ranges(t, out);
        let mut generics = self.b.generics.clone();
        for h in holes {
            let h = self.b.env.syms.intern(self.syms, h);
            generics.push(h);
        }
        let at = decls::BodyScope {
            tables: self.tables,
            names: self.names,
            syms: &self.b.env.syms.over(self.syms),
            m: self.b.module,
            generics: &generics,
            doms: self.b_doms(),
            scoped: &|n: &str| self.owned_named(n),
            item: self.b.item.clone(),
            seen: true,
            drawn: open,
        };
        let (ty, errs, seen) = decls::body_type(&at, &axes, t, arg);
        for (at, name) in seen {
            self.resolve(at, Resolution::written(name));
        }
        self.resolve_owned_paths(t);
        for e in errs {
            self.err(span, e);
        }
        super::unify::const_errors(self.values, &ty, &mut self.sink);
        let ty = self.fresh_sets(&ty);
        let ty = if open {
            self.open_holes_at(&ty, span)
        } else {
            ty
        };
        let ty = if holes.is_empty() {
            ty
        } else {
            let tys: Vec<Ty> = (0..self.b.generics.len())
                .map(Ty::Param)
                .chain(holes.iter().map(|_| self.new_ty(VarKind::Hole, span)))
                .collect();
            Subst {
                tys: &tys,
                sets: &[],
            }
            .ty(&ty)
        };
        self.owe_struct_bounds(&ty, true, span);
        ty
    }
    /// `t` with each `_` a variable, placed at `span`.
    fn open_holes_at(&mut self, t: &Ty, span: Span) -> Ty {
        match t {
            Ty::Hole => self.new_ty(VarKind::Hole, span),
            t => t.map_parts(&mut |t| self.open_holes_at(t, span), &mut SetTy::clone),
        }
    }
}
