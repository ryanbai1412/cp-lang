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
    /// Field `k` of `e`'s struct as a type argument: a range field keeps its ends, so a trait
    /// call at the field finds the range's impl.
    pub(crate) fn field_targ(&mut self, e: &Ty, k: usize, env: &Env) -> CTy {
        let CTy::Struct(d, ts, ss) = self.targ(e, env).unlent().clone() else {
            return self.field_ty(e, k, env);
        };
        if let Some(field) = ts.fields().get(k) {
            return field.clone();
        }
        let Some(t) = (self.v.structs)(d).get(k).cloned() else {
            return CTy::Error;
        };
        let inner = Env {
            targs: &ts,
            sets: &ss,
            own: None,
            checks: env.checks,
        };
        self.targ(&t, &inner)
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
        let mut maps = Vec::new();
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
            renamed(&mut b, &map);
            maps.push(map);
            b
        });
        self.making.slots.push((w, maps));
        let always = Expr {
            kind: EK::Bool(true),
            ty: CTy::Bool,
            site: 0,
        };
        Stmt::If(always, each.into_iter().flatten().collect(), Vec::new())
    }
    /// The slots walks added to `out`, each named and declared as the local it copies.
    pub(crate) fn walked_locals(&mut self, out: &mut Func<CTy>) {
        // An empty walk has no field zero to type its template locals with. Its body
        // produces no instructions, so those reserved slots hold no value.
        for (walk, slots) in &self.making.slots {
            if slots.is_empty() {
                for (i, ty) in self.making.generic.iter().enumerate() {
                    if walked_in(ty, *walk) {
                        out.locals[i] = CTy::Unit;
                    }
                }
            }
        }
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
    /// A local the walk before it kept per field is read from that field's slot.
    pub(crate) fn walk_build(&mut self, w: u32, of: &Ty, each: &Expr<Ty>, env: &Env) -> EK<CTy> {
        let maps = (self.making.slots.iter().rev())
            .find(|(v, _)| *v == w)
            .map(|(_, m)| m.clone())
            .unwrap_or_default();
        let mut k = 0;
        EK::MakeStruct(self.unrolled(w, of, env, |l| {
            let mut b = vec![Stmt::Expr(l.expr(each, env))];
            if let Some(map) = maps.get(k) {
                renamed(&mut b, map);
            }
            k += 1;
            let Some(Stmt::Expr(e)) = b.pop() else {
                unreachable!("one expression statement in, one out")
            };
            e
        }))
    }
}

/// Whether `t` is or holds walk `w`'s field.
fn walked_in(t: &Ty, w: u32) -> bool {
    match t {
        Ty::Walked(e, v) => *v == w || walked_in(e, w),
        Ty::Struct(_, ts, _) => ts.iter().any(|t| walked_in(t, w)),
        Ty::Fn(ps, r, _) => ps.iter().chain([&**r]).any(|t| walked_in(t, w)),
        Ty::Raw(e) | Ty::Ref(e) | Ty::Lent(e) | Ty::Mut(e) | Ty::Lends(e) | Ty::RangeTo(e, ..) => {
            walked_in(e, w)
        }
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

/// `b` with each local a walk copied read from its copy at this field.
fn renamed(b: &mut [Stmt<CTy>], map: &BTreeMap<usize, usize>) {
    cpl_ir::ir::visit_places(b, &mut |mut p| loop {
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
}
