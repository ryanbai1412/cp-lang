//! The set parameters and lambdas a type names, for `Link::params_named`.

use super::*;

/// The set parameters some types name, and each lambda's set arguments among them, which count
/// only where that lambda names them (`Link::params_named`).
#[derive(Default)]
pub(crate) struct Named<'t> {
    pub(crate) sets: BTreeSet<usize>,
    pub(crate) lambdas: Vec<(LambdaId, &'t [SetTy])>,
}
impl<'t> Named<'t> {
    pub(crate) fn ty(&mut self, t: &'t Ty) {
        match t {
            Ty::Struct(_, ts, ss) => {
                ts.iter().for_each(|t| self.ty(t));
                ss.iter().for_each(|s| self.set(s));
            }
            Ty::Fn(ps, r, s) => {
                ps.iter().chain([&**r]).for_each(|t| self.ty(t));
                self.set(s);
            }
            Ty::Raw(t)
            | Ty::Ref(t)
            | Ty::Lent(t)
            | Ty::Mut(t)
            | Ty::Lends(t)
            | Ty::RangeTo(t, ..)
            | Ty::Field(t, _)
            | Ty::Walked(t, _) => self.ty(t),
            Ty::Clo(c) => self.clo(c),
            Ty::Int
            | Ty::Range(..)
            | Ty::RangeOf(_)
            | Ty::AnyRange(_)
            | Ty::Bool
            | Ty::Char
            | Ty::U64
            | Ty::I128
            | Ty::F64
            | Ty::Unit
            | Ty::Param(_)
            | Ty::Dom(_)
            | Ty::Var(_)
            | Ty::RangeEnds { .. }
            | Ty::Const(_)
            | Ty::Error(_)
            | Ty::Hole => {}
        }
    }
    pub(crate) fn set(&mut self, s: &'t SetTy) {
        match s {
            SetTy::Param(i) => {
                self.sets.insert(*i);
            }
            SetTy::Closed(ms) => {
                for m in ms {
                    match m {
                        Member::Clo(c) => self.clo(c),
                        Member::Sub(s) => self.set(s),
                    }
                }
            }
            SetTy::Var(_)
            | SetTy::Open
            | SetTy::AddedAt(_)
            | SetTy::RetSlot(_)
            | SetTy::Global(..) => {}
        }
    }
    fn clo(&mut self, c: &'t CloRef) {
        match c {
            CloRef::Item(f) => {
                f.targs.iter().for_each(|t| self.ty(t));
                f.sets.iter().for_each(|s| self.set(s));
            }
            CloRef::Lambda(id, ts, ss) => {
                ts.iter().for_each(|t| self.ty(t));
                self.lambdas.push((*id, ss));
            }
        }
    }
}
