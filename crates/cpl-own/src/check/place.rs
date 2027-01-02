//! Aliasing needs the known prefix of a place. Taking or restoring a
//! field requires an exact path in owned storage.
use super::{root, Var};
use crate::generic::Bodies;
use cpl_ir::ir::Place;
use cpl_ty::ty::Ty;

/// A variable, or a path into it: `s.a` and `s.b` are apart (R05.10.3), and so are `a[0]` and
/// `a[2]` (R05.8.2).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Pl {
    pub(super) var: Var,
    pub(super) path: Vec<Step>,
}

/// One step under a variable: a field, or the cell at a literal key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Step {
    Field(usize),
    Key(i64),
}

impl Pl {
    pub(super) fn whole(var: Var) -> Pl {
        Pl {
            var,
            path: Vec::new(),
        }
    }
    /// The cell at literal key `k` of this place.
    pub(super) fn cell(mut self, k: i64) -> Pl {
        self.path.push(Step::Key(k));
        self
    }
    /// The fields this place goes through under its variable, up to the first cell.
    pub(super) fn fields(&self) -> impl Iterator<Item = usize> + '_ {
        (self.path.iter()).map_while(|s| match s {
            Step::Field(i) => Some(*i),
            Step::Key(_) => None,
        })
    }
    pub(super) fn overlaps(&self, o: &Pl) -> bool {
        if self.var != o.var {
            return false;
        }
        for (a, b) in self.path.iter().zip(&o.path) {
            if a != b {
                // A lender can implement a key with storage in any field.
                // Steps after this point no longer have a common base.
                return matches!(
                    (a, b),
                    (Step::Key(_), Step::Field(_)) | (Step::Field(_), Step::Key(_))
                );
            }
        }
        true
    }
}

enum Projection {
    Owned,
    Indirect,
    Prefix,
}

fn project(b: &Bodies, p: &Place<Ty>) -> Option<(Pl, Projection)> {
    match p {
        Place::Local(_) | Place::Global(_) | Place::Named(_) => {
            Some((Pl::whole(root(b, p)?), Projection::Owned))
        }
        Place::Field(q, i) => {
            let (mut place, kind) = project(b, q)?;
            if !matches!(kind, Projection::Prefix) {
                place.path.push(Step::Field(*i));
            }
            Some((place, kind))
        }
        Place::Deref(q) | Place::Through(q) => {
            let (place, kind) = project(b, q)?;
            let kind = match kind {
                Projection::Owned => Projection::Indirect,
                other => other,
            };
            Some((place, kind))
        }
        // A walked field can be any field. Payloads and cells also
        // alias the whole prefix, even through a later dereference.
        Place::Walked(_, q, _) | Place::Variant(q, _) | Place::Slot(q, _) => {
            Some((project(b, q)?.0, Projection::Prefix))
        }
    }
}

pub(super) fn pl(b: &Bodies, p: &Place<Ty>) -> Option<Pl> {
    project(b, p).map(|(place, _)| place)
}

pub(super) fn field_path(b: &Bodies, p: &Place<Ty>) -> Option<(Var, Vec<Step>)> {
    let (place, Projection::Owned) = project(b, p)? else {
        return None;
    };
    Some((place.var, place.path))
}
