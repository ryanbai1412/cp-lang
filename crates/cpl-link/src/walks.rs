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
    /// `Stmt::Walk`: its body once per field, in order, as one block.
    pub(crate) fn walk_stmt(&mut self, w: u32, of: &Ty, body: &[Stmt<Ty>], env: &Env) -> Stmt<CTy> {
        let each = self.unrolled(w, of, env, |l| l.block(body, env));
        let always = Expr {
            kind: EK::Bool(true),
            ty: CTy::Bool,
            site: 0,
        };
        Stmt::If(always, each.into_iter().flatten().collect(), Vec::new())
    }
    /// `EK::WalkBuild`: the struct of `each` at every field.
    pub(crate) fn walk_build(&mut self, w: u32, of: &Ty, each: &Expr<Ty>, env: &Env) -> EK<CTy> {
        EK::MakeStruct(self.unrolled(w, of, env, |l| l.expr(each, env)))
    }
}
