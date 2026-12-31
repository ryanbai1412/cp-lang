//! Library consts: link gives each one a body reads a global and runs its initializer before
//! main, after the initializers of the consts it reads.
use super::*;
use cpl_base::ids::ItemNo;
use cpl_ir::whole::Named;

impl Linker<'_> {
    /// The library consts `f`'s body reads, in the order it first reads them.
    pub(super) fn const_reads(&mut self, func: &FuncKey, f: &Func<Ty>) -> Vec<ItemNo> {
        match self.cache.const_reads.get(func) {
            Some(r) => r.clone(),
            None => {
                let mut read = Vec::new();
                let mut body = f.body.clone();
                visit_places(&mut body, &mut |p| {
                    // A const is the root of the places it heads: `one.v` reads `one`.
                    let mut p: &Place<Ty> = p;
                    loop {
                        match p {
                            Place::Field(b, _)
                            | Place::Walked(_, b, _)
                            | Place::Variant(b, _)
                            | Place::Deref(b)
                            | Place::Slot(b, _)
                            | Place::Through(b) => p = b,
                            Place::Named(Named::Const(c)) => {
                                if !read.contains(c) {
                                    read.push(*c);
                                }
                                break;
                            }
                            Place::Named(Named::Top(_)) | Place::Local(_) | Place::Global(_) => {
                                break
                            }
                        }
                    }
                });
                self.cache.const_reads.insert(func.clone(), read.clone());
                read
            }
        }
    }
    /// Const `c`'s type: its initializer's result, an error where it has no body.
    pub(super) fn const_ty(&mut self, c: ItemNo) -> CTy {
        if let Some(t) = self.cache.const_tys.get(&c) {
            return t.clone();
        }
        let none = Env {
            checks: self.v.checks,
            targs: &[],
            sets: &[],
            own: None,
        };
        let ret = self.body(&FuncKey::Const(c)).map(|init| init.ret.clone());
        let t = ret.map_or(CTy::Error, |r| self.ty(&r, &none).unlent().clone());
        self.cache.const_tys.insert(c, t.clone());
        t
    }
    /// Const `c`'s global: the next one, when a body first reads it, its initializer an instance.
    pub(super) fn konst(&mut self, c: ItemNo) -> usize {
        if let Some(g) = self.globals.by_const.get(&c) {
            return *g;
        }
        let key = FuncKey::Const(c);
        let ty = self.const_ty(c);
        let made = (self.body(&key)).map(|init| init.name.clone());
        let name = match &made {
            Some(name) => name.clone(),
            None => {
                self.errors.push(unlowered(&key));
                String::new()
            }
        };
        let g = self.globals.types.len();
        self.globals.types.push(ty);
        let (top, mutable, temp) = (true, false, false);
        self.globals.rows.push(GlobalRow {
            name,
            top,
            mutable,
            temp,
            binds: None,
        });
        self.globals.by_const.insert(c, g);
        if made.is_some() {
            self.intern(InstKey {
                checks: self.v.checks,
                func: key,
                targs: vec![],
                sets: vec![],
            });
        }
        g
    }
}
