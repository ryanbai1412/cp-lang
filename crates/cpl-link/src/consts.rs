//! Library consts: link gives each one a body reads a global and runs its initializer before
//! main, after the initializers of the consts it reads.
use super::*;
use cpl_ir::whole::Named;

impl Linker<'_> {
    /// Gives each library const `f`'s body reads a global, the first time any body reads it.
    pub(super) fn reach_consts(&mut self, func: &FuncKey, f: &Func<Ty>) {
        let read = match self.cache.const_reads.get(func) {
            Some(r) => r.clone(),
            None => {
                let mut read = BTreeSet::new();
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
                                read.insert(*c);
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
        };
        for c in read {
            self.konst(c);
        }
    }
    /// Const `c`'s global: the next one, when a body first reads it, its initializer an instance.
    fn konst(&mut self, c: cpl_base::ids::ItemNo) -> Option<usize> {
        if let Some(g) = self.globals.by_const.get(&c) {
            return Some(*g);
        }
        let key = FuncKey::Const(c);
        let none = Env {
            targs: &[],
            sets: &[],
            own: None,
            deps: &[],
            targ_deps: &[],
        };
        let made = (self.body(&key)).map(|init| (init.ret.clone(), init.name.clone()));
        let (ty, name) = match &made {
            Some((ret, name)) => (self.ty(ret, &none).unlent().clone(), name.clone()),
            None => {
                self.errors.push(unlowered(&key));
                (CTy::Error, String::new())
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
                func: key,
                targs: vec![],
                sets: vec![],
            });
        }
        Some(g)
    }
}
