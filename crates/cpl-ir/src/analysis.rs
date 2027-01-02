//! Local effects on linked IR. The shared walk visits nested targets, arguments,
//! event values and blocks. Effects describe what can happen, in no particular
//! order. A call includes arbitrary callee effects, a suspension arbitrary caller
//! effects. Clients must account for those separately from direct accesses.
use crate::ir::*;
use crate::prog::CTy;
#[cfg(test)]
use cpl_ty::intr::Intr;

#[derive(Debug, PartialEq)]
pub enum Effect<'a> {
    Bind(usize),
    /// A new callback parameter on each entry, never a store through the parameter.
    RegionItem(usize),
    Read(&'a Place),
    Index(usize),
    Store(&'a Place),
    BorrowMut(&'a Place),
    Address(&'a Place),
    Loan(&'a Place),
    Consume(&'a Place),
    Drop(&'a Place),
    Trap(Site),
    Call,
    Suspend,
    Trace,
    Machine,
    StorageWrite,
    Allocate,
}

/// Stream effects to a consumer without building sets for facts it ignores.
pub struct Effects<F>(pub F);

impl<'a, F: FnMut(Effect<'a>)> Walk<'a, CTy> for Effects<F> {
    fn place(&mut self, place: &'a Place) {
        place.indices(|index| self.0(Effect::Index(index)));
    }

    fn statement(&mut self, stmt: &'a Stmt<CTy>) {
        use Effect::*;
        match stmt {
            Stmt::Assign(p, _) => self.0(Store(p)),
            Stmt::LendOut(p) => {
                self.0(BorrowMut(p));
                self.0(Suspend);
            }
            Stmt::Drop(p) => self.0(Drop(p)),
            Stmt::Yield(_) => self.0(Suspend),
            Stmt::Region { var, .. } => {
                self.0(Call);
                self.0(RegionItem(*var));
            }
            Stmt::Check { site, .. } => self.0(Trap(*site)),
            Stmt::Event(_) => self.0(Trace),
            Stmt::Walk { gen, .. } => match *gen {},
            Stmt::Let(local, _) => self.0(Bind(*local)),
            Stmt::Expr(_)
            | Stmt::If(..)
            | Stmt::Loop(..)
            | Stmt::Switch(..)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::Return(_)
            | Stmt::Fact(_) => {}
        }
    }

    fn argument(&mut self, arg: &'a Arg<CTy>) {
        match arg {
            Arg::Value(_) => {}
            Arg::Lend(p) => self.0(Effect::BorrowMut(p)),
            Arg::View(p) => self.0(Effect::Read(p)),
        }
    }

    fn expression(&mut self, expr: &'a Expr<CTy>) {
        use Effect::*;
        match &expr.kind {
            EK::AddrOf(p) => self.0(Address(p)),
            EK::Lent(p) => self.0(Loan(p)),
            EK::Move(p) => self.0(Consume(p)),
            EK::Copy(p) | EK::Pass(p, ..) => {
                self.0(Read(p));
                // Without a layout a copy may duplicate owned storage.
                self.0(Allocate);
            }
            EK::Tag(p) => self.0(Read(p)),
            EK::Call(..) | EK::CallValue(..) => self.0(Call),
            EK::Intr(op, _, site) => {
                if crate::ops::can_fault(*op) {
                    self.0(Trap(*site));
                }
                use cpl_ty::intr::State;
                match op.state() {
                    State::Machine | State::Input => self.0(Machine),
                    State::Allocate => self.0(Allocate),
                    State::StorageWrite => self.0(StorageWrite),
                    State::None => {}
                }
            }
            EK::Text(_)
            | EK::MakeClosure(_)
            | EK::MakeStruct(_)
            | EK::MakeUnion(..)
            | EK::Inject(_)
            | EK::Widen(_) => self.0(Allocate),
            EK::WalkBuild { gen, .. } => match *gen {},
            EK::Int(_)
            | EK::F64(_)
            | EK::Bool(_)
            | EK::Unit
            | EK::Kept(..)
            | EK::DomLen(_)
            | EK::DomLo(_)
            | EK::DomHeld(_)
            | EK::DomCounted(_)
            | EK::TypeValue(_)
            | EK::HasBound(..) => {}
        }
    }
}

/// Count all mentions, including bindings. A parameter is never a temporary.
pub fn local_uses(n: usize, params: &[(usize, Mode)], body: &[Stmt<CTy>]) -> Vec<usize> {
    let mut uses = vec![0usize; n];
    for (l, _) in params {
        uses[*l] = usize::MAX;
    }
    read_places(body, &mut |p| {
        if let Some(l) = p.local() {
            uses[l] = uses[l].saturating_add(1);
        }
    });
    uses
}

/// A scalar calculation can be delayed past a block if it cannot trap,
/// observe machine state or change storage, and each operand is a constant
/// or an unchanged private local. An escaped local could change across calls.
pub fn movable_scalar(value: &Expr<CTy>, crossed: &[Stmt<CTy>], private: &[bool]) -> bool {
    if let EK::Copy(Place::Local(local)) = value.kind {
        return private[local] && !written(crossed, local, &Place::Local(local));
    }
    if let EK::Intr(op, args, _) = &value.kind {
        return crate::ops::on_scalars(*op)
            && !crate::ops::can_fault(*op)
            && !op.effectful()
            && args
                .iter()
                .all(|arg| matches!(arg, Arg::Value(x) if movable_scalar(x, crossed, private)));
    }
    matches!(value.kind, EK::Int(_) | EK::Bool(_))
}

/// Exclude candidates whose address or loan can outlive a direct read.
pub fn unaddressed(f: &Func<CTy>, candidates: impl Iterator<Item = usize>) -> Vec<bool> {
    let mut available = vec![false; f.locals.len()];
    for l in candidates {
        available[l] = true;
    }
    Effects(|effect| {
        if let Effect::Address(p) | Effect::Loan(p) = effect {
            if let Some(l) = p.local() {
                available[l] = false;
            }
        }
    })
    .block(&f.body);
    available
}

/// Whether a local projection can be invalidated directly in a block.
/// Calls may also mutate an escaped root, so a loan needs a separate
/// privacy proof before using this answer.
pub fn written(body: &[Stmt<CTy>], root: usize, place: &Place) -> bool {
    debug_assert_eq!(place.local(), Some(root));
    let mut changed = false;
    Effects(|effect| {
        use Effect::*;
        changed |= match effect {
            Bind(local) => local == root,
            Store(q) | BorrowMut(q) | Drop(q) | Consume(q) | Address(q) => {
                q.local() == Some(root) && !apart(q, place)
            }
            RegionItem(_) | Index(_) | Read(_) | Loan(_) | Trap(_) | Call | Suspend | Trace
            | Machine | StorageWrite | Allocate => false,
        };
    })
    .block(body);
    changed
}

/// Whether two places of one variable part at a field, so neither holds the other.
fn apart(q: &Place<CTy>, p: &Place<CTy>) -> bool {
    let (q, p) = (path(q), path(p));
    let common = q.iter().zip(&p).find(|(a, b)| a != b);
    matches!(common, Some((Some((true, a)), Some((true, b)))) if a != b)
}

/// A place's steps from its variable out: a field `(true, i)`, a variant `(false, i)`, or
/// another step.
fn path(p: &Place<CTy>) -> Vec<Option<(bool, usize)>> {
    let (b, step) = match p {
        Place::Walked(gen, ..) => match *gen {},
        Place::Local(_) | Place::Global(_) | Place::Named(_) => return Vec::new(),
        Place::Field(b, i) => (b, Some((true, *i))),
        Place::Variant(b, i) => (b, Some((false, *i))),
        Place::Deref(b) | Place::Slot(b, _) | Place::Through(b) => (b, None),
    };
    let mut v = path(b);
    v.push(step);
    v
}

#[cfg(test)]
mod tests {
    use super::Effect::*;
    use super::*;

    fn expr(kind: EK<CTy>) -> Expr<CTy> {
        Expr {
            kind,
            ty: CTy::Int,
            site: 0,
        }
    }

    #[test]
    fn effects_reach_callees_arguments_and_callback_bodies() {
        let block = [Stmt::Region {
            target: Target::Value(Box::new(expr(EK::MakeClosure(vec![expr(EK::AddrOf(
                Place::Local(1),
            ))])))),
            args: vec![Arg::View(Place::Global(2)), Arg::Lend(Place::Local(3))],
            var: 4,
            body: vec![
                Stmt::Assign(Place::Local(5), expr(EK::Move(Place::Local(4)))),
                Stmt::LendOut(Place::Local(5)),
                Stmt::Drop(Place::Local(6)),
            ],
            lend: false,
            bound: false,
            site: 0,
            body_site: 0,
        }];
        let mut effects = Vec::new();
        Effects(|effect| effects.push(effect)).block(&block);
        assert_eq!(
            effects,
            [
                Call,
                RegionItem(4),
                Allocate,
                Address(&Place::Local(1)),
                Read(&Place::Global(2)),
                BorrowMut(&Place::Local(3)),
                Store(&Place::Local(5)),
                Consume(&Place::Local(4)),
                BorrowMut(&Place::Local(5)),
                Suspend,
                Drop(&Place::Local(6)),
            ]
        );
    }

    #[test]
    fn trap_origins_and_machine_reads_survive_nesting() {
        let value = expr(EK::MakeStruct(vec![
            expr(EK::Intr(Intr::ReadInt, vec![], 12)),
            expr(EK::Intr(Intr::InputLeft, vec![], 13)),
            expr(EK::Intr(Intr::Div, vec![], 14)),
            expr(EK::Intr(Intr::AddWrap, vec![], 15)),
        ]));
        let mut effects = Vec::new();
        Effects(|effect| effects.push(effect)).expr(&value);
        assert_eq!(effects, [Allocate, Trap(12), Machine, Machine, Trap(14)]);
    }

    #[test]
    fn only_distinct_fields_separate_loans() {
        let field = |i| Place::Field(Box::new(Place::Local(1)), i);
        let body = [Stmt::Drop(field(0))];
        assert!(written(&body, 1, &Place::Local(1)));
        assert!(written(&body, 1, &field(0)));
        assert!(!written(&body, 1, &field(1)));
        let slot = |i| Place::Slot(Box::new(Place::Local(1)), i);
        assert!(written(&[Stmt::LendOut(slot(0))], 1, &slot(1)));
    }
    #[test]
    fn both_sides_of_a_store_read_their_slot_indices() {
        let slot = |index| Place::Slot(Box::new(Place::Local(1)), index);
        let body = [Stmt::Assign(
            slot(2),
            expr(EK::Intr(Intr::RawGet, vec![Arg::View(slot(3))], 7)),
        )];
        let mut indices = Vec::new();
        Effects(|effect| {
            if let Index(i) = effect {
                indices.push(i);
            }
        })
        .block(&body);
        assert_eq!(indices, [2, 3]);
    }
    #[test]
    fn motion_requires_stable_inputs_and_preserves_trap_order() {
        let read = expr(EK::Copy(Place::Local(0)));
        let store = [Stmt::Assign(Place::Local(0), expr(EK::Int(1)))];
        assert!(movable_scalar(&read, &[], &[true]));
        assert!(!movable_scalar(&read, &store, &[true]));
        assert!(!movable_scalar(&read, &[], &[false]));
        let division = expr(EK::Intr(
            Intr::Div,
            vec![Arg::Value(read), Arg::Value(expr(EK::Int(0)))],
            8,
        ));
        assert!(!movable_scalar(&division, &[], &[true]));
        for op in crate::ops::MACHINE
            .into_iter()
            .filter(|op| crate::ops::reads_input(*op))
        {
            assert!(op.effectful(), "{op:?}");
            assert!(!pure(&expr(EK::Intr(op, vec![], 9))));
        }
    }
    #[test]
    fn entry_binds_a_fresh_item_without_mutating_its_storage() {
        let item = Place::Local(2);
        let region = |body| Stmt::Region {
            target: Target::Inst(0),
            args: vec![],
            var: 2,
            body,
            lend: false,
            bound: false,
            site: 0,
            body_site: 0,
        };
        assert!(!written(&[region(vec![])], 2, &item));
        let store = Stmt::Assign(item.clone(), expr(EK::Int(1)));
        assert!(written(&[region(vec![store])], 2, &item));
    }
}
