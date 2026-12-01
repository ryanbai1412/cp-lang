//! Library consts: link gives each one a body reads a global and runs its initializer before
//! main, after the initializers of the consts it reads.
use super::*;
use cpl_next_ir::whole::Named;

impl Link<'_> {
    /// Gives each library const `f`'s body reads a global, the first time any body reads it.
    pub(super) fn reach_consts(&mut self, func: &FuncKey, f: &Func<Ty>) {
        let read = match self.const_reads.get(func) {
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
                self.const_reads.insert(func.clone(), read.clone());
                read
            }
        };
        for c in read {
            self.konst(c);
        }
    }
    /// Const `c`'s global: the next one, when a body first reads it, its initializer an instance.
    fn konst(&mut self, c: cpl_next_base::ids::ItemNo) -> Option<usize> {
        if let Some(g) = self.consts.get(&c) {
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
        let g = self.globals.len();
        self.globals.push(ty);
        let (top, mutable, temp) = (true, false, false);
        self.const_rows.push(GlobalRow {
            name,
            top,
            mutable,
            temp,
            binds: None,
        });
        self.consts.insert(c, g);
        if made.is_some() {
            self.intern(InstKey {
                func: key,
                targs: vec![],
                sets: vec![],
            });
        }
        Some(g)
    }
    /// Main's first statements: each const's initializer, after those of the consts it reads.
    pub(super) fn init_consts(&self, insts: &mut [Func<CTy>], main: usize) {
        let mut by_slot: Vec<_> = self.consts.iter().map(|(c, g)| (*g, *c)).collect();
        by_slot.sort();
        let (mut order, mut seen) = (Vec::new(), BTreeSet::new());
        for (_, c) in by_slot {
            self.const_after(c, &mut seen, &mut order);
        }
        let made = insts.len();
        let inits: Vec<Stmt<CTy>> = (order.into_iter())
            .filter_map(|c| {
                let k = InstKey {
                    func: FuncKey::Const(c),
                    targs: vec![],
                    sets: vec![],
                };
                let i = *self.index.get(&k).filter(|i| **i < made)?;
                let g = self.consts[&c];
                let call = Expr {
                    kind: EK::Call(Target::Inst(i), Vec::new(), 0),
                    ty: self.globals[g].clone(),
                    site: 0,
                };
                Some(Stmt::Assign(Place::Global(g), call))
            })
            .collect();
        if let Some(m) = insts.get_mut(main) {
            m.body.splice(0..0, inits);
        }
    }
    fn const_after(
        &self,
        c: cpl_next_base::ids::ItemNo,
        seen: &mut BTreeSet<cpl_next_base::ids::ItemNo>,
        order: &mut Vec<cpl_next_base::ids::ItemNo>,
    ) {
        if !seen.insert(c) {
            return;
        }
        for d in self
            .const_reads
            .get(&FuncKey::Const(c))
            .into_iter()
            .flatten()
        {
            self.const_after(*d, seen, order);
        }
        order.push(c);
    }
}
