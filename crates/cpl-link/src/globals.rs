//! The program's globals as linked: the top level's, then one per library const a body reads.
use cpl_base::ids::ItemNo;
use cpl_ir::ir::{Expr, Func, FuncKey, GlobalDecl, GlobalRow, Place, Stmt, Target, EK};
use cpl_ir::prog::{CTy, InstKey};
use cpl_ty::ty::TopValueId;
use std::collections::{BTreeMap, BTreeSet};

/// The consts each generic body reads.
pub(crate) type Reads = BTreeMap<FuncKey, Vec<ItemNo>>;

/// Each global's type; the rows of the const globals, after the program's; each library
/// const's global, by item; and each top-level value's global, as its row says.
pub(crate) struct Globals {
    pub(crate) types: Vec<CTy>,
    pub(crate) rows: Vec<GlobalRow>,
    pub(crate) by_const: BTreeMap<ItemNo, usize>,
    pub(crate) by_top: BTreeMap<TopValueId, usize>,
}

impl Globals {
    /// The top level's globals, before any is typed: each bound value by its row.
    pub(crate) fn new(top: &[GlobalDecl<cpl_ty::ty::Ty>]) -> Self {
        Globals {
            types: Vec::new(),
            rows: Vec::new(),
            by_const: BTreeMap::new(),
            by_top: (top.iter().enumerate())
                .filter_map(|(g, d)| Some((d.row.binds?, g)))
                .collect(),
        }
    }
    /// Main's first statements: each const's initializer, after those of the consts it reads.
    pub(crate) fn init_consts(
        &self,
        reads: &Reads,
        index: &BTreeMap<InstKey, usize>,
        insts: &mut [Func<CTy>],
        main: usize,
        checks: cpl_base::build::Checks,
    ) {
        let mut by_slot: Vec<_> = self.by_const.iter().map(|(c, g)| (*g, *c)).collect();
        by_slot.sort();
        let (mut order, mut seen) = (Vec::new(), BTreeSet::new());
        for (_, c) in by_slot {
            const_after(reads, c, &mut seen, &mut order);
        }
        let made = insts.len();
        let inits: Vec<Stmt<CTy>> = (order.into_iter())
            .filter_map(|c| {
                let k = InstKey {
                    checks,
                    func: FuncKey::Const(c),
                    targs: vec![],
                    sets: vec![],
                };
                let i = *index.get(&k).filter(|i| **i < made)?;
                let g = self.by_const[&c];
                let call = Expr {
                    kind: EK::Call(Target::Inst(i), Vec::new(), 0),
                    ty: self.types[g].clone(),
                    site: 0,
                };
                Some(Stmt::Assign(Place::Global(g), call))
            })
            .collect();
        if let Some(m) = insts.get_mut(main) {
            m.body.splice(0..0, inits);
        }
    }
}

fn const_after(reads: &Reads, c: ItemNo, seen: &mut BTreeSet<ItemNo>, order: &mut Vec<ItemNo>) {
    if !seen.insert(c) {
        return;
    }
    for d in reads.get(&FuncKey::Const(c)).into_iter().flatten() {
        const_after(reads, *d, seen, order);
    }
    order.push(c);
}
