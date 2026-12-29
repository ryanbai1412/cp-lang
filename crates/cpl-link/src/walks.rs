//! A `fields` walk checked once, unrolled here at the instance's types (check.md 5.3a).
use super::*;

impl Linker<'_> {
    /// Field `k` of `e` at the instance's types, read off the argument as linked, so a pack's
    /// lent item is lent (R08.2.13).
    pub(crate) fn field_ty(&mut self, e: &Ty, k: usize, env: &Env) -> CTy {
        let of = self.targ(e, env).unlent().clone();
        (self.cache.shapes.structs.get(&of))
            .and_then(|fs| fs.get(k))
            .cloned()
            .unwrap_or(CTy::Error)
    }
    /// Walk `w`'s index in the unrolling being made.
    pub(crate) fn walk_at(&self, w: u32) -> usize {
        let at = self.making.walks.iter().rev().find(|(v, _)| *v == w);
        at.map_or(0, |(_, k)| *k)
    }
    /// `f` once per field of `of`, with walk `w` at that field's index.
    fn unrolled<R>(
        &mut self,
        w: u32,
        of: &Ty,
        env: &Env,
        mut f: impl FnMut(&mut Self) -> R,
    ) -> Vec<R> {
        let of = self.targ(of, env).unlent().clone();
        let n = self.cache.shapes.structs.get(&of).map_or(0, |fs| fs.len());
        (0..n)
            .map(|k| {
                self.making.walks.push((w, k));
                let r = f(self);
                self.making.walks.pop();
                r
            })
            .collect()
    }
    /// `Stmt::Walk`: its body once per field, in order, as one block. A local whose type is
    /// the walk's field gets a slot of its own for each field, of that field's type.
    pub(crate) fn walk_stmt(&mut self, w: u32, of: &Ty, body: &[Stmt<Ty>], env: &Env) -> Stmt<CTy> {
        let own: Vec<usize> = (0..self.making.generic.len())
            .filter(|&x| walked_in(&self.making.generic[x], w))
            .collect();
        let each = self.unrolled(w, of, env, |l| {
            let mut map = BTreeMap::new();
            for &x in &own {
                let t = l.ty(&l.making.generic[x].clone(), env).unlent().clone();
                l.making.frame[x] = t.clone();
                map.insert(x, l.making.frame.len());
                l.making.frame.push(t);
                l.making.copied.push(x);
            }
            let mut b = l.block(body, env);
            cpl_ir::ir::visit_places(&mut b, &mut |mut p| loop {
                p = match p {
                    Place::Local(x) => break *x = map.get(x).copied().unwrap_or(*x),
                    Place::Field(b, _)
                    | Place::Variant(b, _)
                    | Place::Deref(b)
                    | Place::Through(b)
                    | Place::Slot(b, _) => b,
                    Place::Global(_) | Place::Named(_) => break,
                    Place::Walked(gen, ..) => match *gen {},
                };
            });
            b
        });
        let always = Expr {
            kind: EK::Bool(true),
            ty: CTy::Bool,
            site: 0,
        };
        Stmt::If(always, each.into_iter().flatten().collect(), Vec::new())
    }
    /// The slots walks added to `out`, each named and declared as the local it copies.
    pub(crate) fn walked_locals(&mut self, out: &mut Func<CTy>) {
        let n = out.locals.len();
        out.temps.resize(n, true);
        out.vars.resize(n, false);
        out.lent.resize(n, false);
        out.names.resize(n, String::new());
        for (k, &x) in self.making.copied.iter().enumerate() {
            out.locals.push(self.making.frame[n + k].clone());
            out.names.push(out.names[x].clone());
            out.temps.push(out.temps[x]);
            out.vars.push(out.vars[x]);
            out.lent.push(out.lent[x]);
            out.declared.push(out.declared[x].clone());
        }
    }
    /// `EK::WalkBuild`: the struct of `each` at every field.
    pub(crate) fn walk_build(&mut self, w: u32, of: &Ty, each: &Expr<Ty>, env: &Env) -> EK<CTy> {
        EK::MakeStruct(self.unrolled(w, of, env, |l| l.expr(each, env)))
    }
}

/// Whether `t` is or holds walk `w`'s field.
fn walked_in(t: &Ty, w: u32) -> bool {
    match t {
        Ty::Walked(e, v) => *v == w || walked_in(e, w),
        Ty::Struct(_, ts, _) => ts.iter().any(|t| walked_in(t, w)),
        Ty::Fn(ps, r, _) => ps.iter().chain([&**r]).any(|t| walked_in(t, w)),
        Ty::Raw(e)
        | Ty::Ref(e)
        | Ty::Lent(e)
        | Ty::Mut(e)
        | Ty::Lends(e)
        | Ty::Field(e, _)
        | Ty::RangeTo(e, ..) => walked_in(e, w),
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
        | Ty::Dom(_)
        | Ty::Var(_)
        | Ty::Error(_)
        | Ty::Hole => false,
    }
}
