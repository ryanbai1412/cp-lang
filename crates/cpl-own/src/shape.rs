//! The type questions own's walk asks of the bodies it walks, so one walk runs over link's
//! instances and, per item, over a scope's generic bodies.

use cpl_ir::ir::{Func, IrStage, Target};
use cpl_ir::prog::{CTy, Program};

/// A type of the IR the walk reads: link's or a generic body's.
pub(crate) trait Stage: IrStage + Clone + Eq + std::hash::Hash + std::fmt::Debug {}
impl<T: IrStage + Clone + Eq + std::hash::Hash + std::fmt::Debug> Stage for T {}

/// The bodies one walk visits, by index, and what their types hold.
pub(crate) trait Shape<T: Stage> {
    fn get(&self, i: usize) -> Option<&Func<T>>;
    /// The body the program's top level runs in.
    fn main(&self) -> usize;
    fn global(&self, g: usize) -> Option<&T>;
    fn plain(&self, t: &T) -> bool;
    fn stores(&self, t: &T) -> bool;
    fn parts(&self, t: &T) -> Vec<T>;
    /// The body a call names, when it names one.
    fn direct(&self, t: &Target<T>) -> Option<usize>;
    /// The body of the closure a value of `t` is.
    fn closure(&self, t: &T) -> Option<usize>;
    /// The walk enters body `i`: a generic body's types mean its own parameters there.
    fn enter(&self, _: usize) {}
    /// The global a place names before link numbers it.
    fn named(&self, _: &T::Named) -> Option<usize> {
        None
    }
}

impl Shape<CTy> for Program {
    fn get(&self, i: usize) -> Option<&Func<CTy>> {
        self.insts.get(i)
    }
    fn main(&self) -> usize {
        self.main
    }
    fn global(&self, g: usize) -> Option<&CTy> {
        self.globals.get(g)
    }
    fn plain(&self, t: &CTy) -> bool {
        Program::plain(self, t)
    }
    fn stores(&self, t: &CTy) -> bool {
        Program::stores(self, t)
    }
    fn parts(&self, t: &CTy) -> Vec<CTy> {
        Program::parts(self, t)
    }
    fn direct(&self, t: &Target<CTy>) -> Option<usize> {
        match t {
            Target::Inst(i) => Some(*i),
            _ => None,
        }
    }
    fn closure(&self, t: &CTy) -> Option<usize> {
        let CTy::Clo(k) = t else { return None };
        self.index.get(k).copied()
    }
}
