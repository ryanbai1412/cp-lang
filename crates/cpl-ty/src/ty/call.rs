//! A function reference and how a call passes values to it.
use super::{FnId, SetTy, Ty};

/// How a non-`mut` argument is passed (R05.2.3). The actual value may
/// still be a plain bit copy after specialization in either case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByValue {
    Read,
    Own,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FnRef {
    pub decl: FnId,
    pub targs: Vec<Ty>,
    pub sets: Vec<SetTy>,
    /// Which copy of a `uses` fn: 0 is the one under its contexts' defaults; `k` the one checked
    /// under the `k`-th distinct set of context values a call gave it (R09.1.4).
    pub ctx: u64,
    /// By param, the lent marks a read param's written type is given (ownership.md 3b.1):
    /// `None` where the written type stands; empty when every one does.
    pub lent: Vec<Option<Ty>>,
}
cpl_persist::persist!(FnRef {
    decl,
    targs,
    sets,
    ctx,
    lent
});

impl FnRef {
    /// A call of `decl` at its written param types.
    pub fn new(decl: FnId, targs: Vec<Ty>, sets: Vec<SetTy>, ctx: u64) -> FnRef {
        let lent = Vec::new();
        FnRef {
            decl,
            targs,
            sets,
            ctx,
            lent,
        }
    }
    /// Which parameter layout binds type arguments at this call. A borrow
    /// already present in the parameter belongs only to that input.
    pub fn param_layout<'a>(shapes: &'a [Option<Ty>], i: usize, declared: &'a Ty) -> &'a Ty {
        shapes.get(i).and_then(Option::as_ref).unwrap_or(declared)
    }

    /// The same fn, its type and set arguments each mapped.
    pub fn map(&self, ty: impl Fn(&Ty) -> Ty, set: impl Fn(&SetTy) -> SetTy) -> FnRef {
        FnRef {
            decl: self.decl,
            targs: self.targs.iter().map(&ty).collect(),
            sets: self.sets.iter().map(set).collect(),
            ctx: self.ctx,
            lent: (self.lent.iter()).map(|t| t.as_ref().map(&ty)).collect(),
        }
    }
}
