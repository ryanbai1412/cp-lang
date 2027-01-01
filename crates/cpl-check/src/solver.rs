//! A body's type and set variables and reversible writes. A nested commit
//! keeps its log for the parent. Only the outermost commit can forget it.
use super::nest::{TyVar, Vars};
use super::*;
use std::borrow::Cow;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Solver {
    /// This body's type and set variables.
    pub(super) tys: Vars<TyVar>,
    pub(super) sets: Vars<SetVar>,
    /// What the open trials' writes overwrote, newest last, for `discard` to put back.
    undo: Vec<Undo>,
    /// How many trials are open: a write is logged only inside one.
    trials: usize,
    /// How many of other bodies' variables this body's check solved: a checker bug (L2).
    pub(super) foreign: u32,
    /// The use that first decided each type, when the checker traces inference.
    decisions: BTreeMap<usize, String>,
    /// Contributions this body will publish when it closes.
    pub(super) adds: Adds,
    /// How many set parameters the body's fn takes, its result slots last: `SetTy::Param(i)`.
    pub(super) params: usize,
}

/// A write a trial made, as what it overwrote: `discard` puts it back.
enum Undo {
    /// Type variable `x`'s solution and remembered failure before the write.
    Var(usize, Option<Ty>, Option<Cause>),
    /// Set variable `x` before the write.
    Set(usize, SetVar),
    /// What fn `k.0`'s set `k.1` held from this body before the write.
    ParamAdd((FnId, usize), Option<usize>),
    /// What global `k.0`'s set `k.1` held from this body before the write.
    GlobalAdd((usize, usize), Option<usize>),
    /// The use that decided variable `x`, first noted inside the trial.
    Decided(usize),
}

/// The part of a trial that belongs to the solver. Consumed exactly once.
#[must_use]
pub(super) struct Checkpoint {
    depth: usize,
    start: usize,
}

impl Solver {
    pub(super) fn begin(&mut self) -> Checkpoint {
        self.trials += 1;
        Checkpoint {
            depth: self.trials,
            start: self.undo.len(),
        }
    }

    pub(super) fn commit(&mut self, point: Checkpoint) {
        debug_assert_eq!(point.depth, self.trials);
        self.trials -= 1;
        if self.trials == 0 {
            self.undo.clear();
        }
    }

    pub(super) fn rollback(&mut self, point: Checkpoint) {
        debug_assert_eq!(point.depth, self.trials);
        for change in self.undo.drain(point.start..).rev() {
            match change {
                Undo::Var(x, solved, failed) => {
                    let v = &mut self.tys[x];
                    (v.solved, v.failed) = (solved, failed);
                }
                Undo::Set(x, was) => self.sets[x] = was,
                Undo::ParamAdd(k, had) => restore(&mut self.adds.0, k, had),
                Undo::GlobalAdd(k, had) => restore(&mut self.adds.1, k, had),
                Undo::Decided(x) => {
                    self.decisions.remove(&x);
                }
            }
        }
        self.trials -= 1;
    }

    pub(super) fn note_decision(&mut self, x: usize, at: &str) {
        if let std::collections::btree_map::Entry::Vacant(slot) = self.decisions.entry(x) {
            slot.insert(at.to_owned());
            if self.trials > 0 {
                self.undo.push(Undo::Decided(x));
            }
        }
    }

    pub(super) fn decision(&self, x: usize) -> Option<&str> {
        self.decisions.get(&x).map(String::as_str)
    }

    /// Logs type variable `x` as it is before a write, inside a trial: `discard` puts it back.
    fn log_var(&mut self, x: usize) {
        if self.tys.foreign(x) {
            self.foreign += 1;
        }
        if self.trials > 0 {
            let v = &self.tys[x];
            let was = Undo::Var(x, v.solved.clone(), v.failed.clone());
            self.undo.push(was);
        }
    }
    fn log_set(&mut self, x: usize) {
        if self.sets.foreign(x) {
            self.foreign += 1;
        }
        if self.trials > 0 {
            let was = Undo::Set(x, self.sets[x].clone());
            self.undo.push(was);
        }
    }
    /// `v`'s root; another body's variable is its own, never read through its store.
    pub(super) fn root(&self, mut v: usize) -> usize {
        if self.sets.foreign(v) {
            return v;
        }
        while let SetVar::Link(n) = &self.sets[v] {
            v = *n;
        }
        v
    }
    /// Read through solved variables.
    pub(super) fn shallow_ref<'t>(&'t self, mut t: &'t Ty) -> &'t Ty {
        while let Ty::Var(v) = t {
            if self.tys.foreign(*v) {
                break;
            }
            let Some(next) = &self.tys[*v].solved else {
                break;
            };
            t = next;
        }
        t
    }

    /// A head that survives writes during unification. Only a variable can
    /// lead into the solver's storage. Borrow all other subtrees directly.
    pub(super) fn operand<'t>(&self, t: &'t Ty) -> Cow<'t, Ty> {
        if matches!(t, Ty::Var(_)) {
            Cow::Owned(self.shallow_ref(t).clone())
        } else {
            Cow::Borrowed(t)
        }
    }

    pub(super) fn shallow_set(&self, s: &SetTy) -> SetTy {
        match s {
            SetTy::Var(v) => {
                let r = self.root(*v);
                match &self.sets[r] {
                    SetVar::Bound(b) => b.clone(),
                    SetVar::Root(_) | SetVar::Link(_) => SetTy::Var(r),
                }
            }
            other => other.clone(),
        }
    }

    pub(super) fn add_member(&mut self, x: usize, m: Member) {
        self.log_set(x);
        if let SetVar::Root(ms) = &mut self.sets[x] {
            ms.push(m);
        }
    }

    /// Replace a root, preserving its previous members for the new owner.
    fn replace_root(&mut self, x: usize, to: SetVar) -> Vec<Member> {
        self.log_set(x);
        let SetVar::Root(ms) = std::mem::replace(&mut self.sets[x], to) else {
            unreachable!("shallow_set follows links and bindings");
        };
        ms
    }

    pub(super) fn bind_global(&mut self, x: usize, g: usize, k: usize) {
        let ms = self.replace_root(x, SetVar::Bound(SetTy::Global(g, k)));
        self.global_add((g, k), ms);
    }

    /// Two variables join at one root. When a nonempty root meets a
    /// parameter or global, publish its members to the owner of that set.
    pub(super) fn unify_set(&mut self, a: &SetTy, b: &SetTy, decl: Option<FnId>) -> bool {
        let (a, b) = (self.shallow_set(a), self.shallow_set(b));
        match (a, b) {
            (SetTy::Var(x), SetTy::Var(y)) => {
                if x == y {
                    return true;
                }
                let ms = self.replace_root(x, SetVar::Link(y));
                self.log_set(y);
                if let SetVar::Root(into) = &mut self.sets[y] {
                    into.extend(ms);
                }
            }
            (SetTy::Var(x), other) | (other, SetTy::Var(x)) => {
                if matches!(&self.sets[x], SetVar::Root(ms) if ms.is_empty()) {
                    self.replace_root(x, SetVar::Bound(other));
                } else if let (SetTy::Param(j), Some(g)) = (&other, decl) {
                    let key = (g, *j);
                    let ms = self.replace_root(x, SetVar::Bound(other));
                    self.param_add(key, ms);
                } else if let SetTy::Global(g, k) = other {
                    self.bind_global(x, g, k);
                } else {
                    self.add_member(x, Member::Sub(other));
                }
            }
            (SetTy::Global(g, k), SetTy::Global(h, j)) if (g, k) != (h, j) => {
                self.global_add((g, k), [Member::Sub(SetTy::Global(h, j))]);
                self.global_add((h, j), [Member::Sub(SetTy::Global(g, k))]);
            }
            (SetTy::Param(i), SetTy::Param(j)) if i != j => {
                let Some(g) = decl else { return false };
                self.param_add((g, i), [Member::Sub(SetTy::Param(j))]);
                self.param_add((g, j), [Member::Sub(SetTy::Param(i))]);
            }
            (a, b) => return a == b,
        }
        true
    }

    fn occurs(&self, x: usize, t: &Ty) -> bool {
        match self.shallow_ref(t) {
            Ty::Var(y) => x == *y,
            other => super::unify::any_ty(other, &mut |part| self.occurs(x, part)),
        }
    }

    /// Only the first failure supplies a diagnostic for this variable.
    pub(super) fn fail(&mut self, x: usize, cause: Cause) -> bool {
        if self.tys[x].failed.is_some() {
            return false;
        }
        self.log_var(x);
        self.tys[x].failed = Some(cause);
        true
    }

    /// A variable cannot bind to a type containing itself. Forward any
    /// remembered failure to a variable that remains open.
    pub(super) fn bind(&mut self, x: usize, t: Ty) -> bool {
        if self.occurs(x, &t) {
            return false;
        }
        self.log_var(x);
        if let (Some(cause), Ty::Var(y)) = (self.tys[x].failed.clone(), self.shallow_ref(&t)) {
            self.fail(*y, cause);
        }
        self.tys[x].solved = Some(t);
        true
    }

    pub(super) fn param_add(&mut self, k: (FnId, usize), ms: impl IntoIterator<Item = Member>) {
        if self.trials > 0 {
            let had = self.adds.0.get(&k).map(Vec::len);
            self.undo.push(Undo::ParamAdd(k, had));
        }
        self.adds.0.entry(k).or_default().extend(ms);
    }

    pub(super) fn global_add(&mut self, k: (usize, usize), ms: impl IntoIterator<Item = Member>) {
        if self.trials > 0 {
            let had = self.adds.1.get(&k).map(Vec::len);
            self.undo.push(Undo::GlobalAdd(k, had));
        }
        self.adds.1.entry(k).or_default().extend(ms);
    }
}

// An absent slot and an existing empty slot publish different answers.
fn restore<K: Ord>(map: &mut BTreeMap<K, Vec<Member>>, key: K, had: Option<usize>) {
    match had {
        Some(n) => map.entry(key).or_default().truncate(n),
        None => {
            map.remove(&key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unification_borrows_nested_operands_even_with_open_variables() {
        let solver = Solver::default();
        let ty = Ty::Raw(Box::new(Ty::Var(0)));
        assert!(matches!(solver.operand(&ty), Cow::Borrowed(_)));
    }

    #[test]
    fn rollback_restores_types_sets_and_the_presence_of_callback_slots() {
        let mut solver = Solver::default();
        let at = ItemId::file(cpl_diag::FileId::new("test.cp"), "test".into()).at(Span::default());
        for _ in 0..2 {
            solver.tys.push(TyVar {
                solved: None,
                failed: None,
                dropped: false,
                origin: VarOrigin {
                    at: at.clone(),
                    kind: VarKind::Hole,
                },
            });
        }
        let set = solver.sets.push(SetVar::Root(vec![]));
        let param = (FnId(cpl_base::ids::ItemNo(1)), 0);
        let member = Member::Sub(SetTy::Param(0));
        solver.param_add(param, []);
        solver.global_add((0, 0), [member.clone()]);
        let original = solver.adds.clone();
        let outer = solver.begin();
        solver.note_decision(0, "outer");
        assert!(solver.fail(0, Cause::Unobserved(at)));

        assert!(solver.bind(0, Ty::Var(1)));
        assert!(solver.tys[1].failed.is_some());
        let inner = solver.begin();
        assert!(!solver.bind(1, Ty::Raw(Box::new(Ty::Var(0)))));
        assert!(solver.bind(1, Ty::Int));
        let operand = solver.operand(&Ty::Var(0));
        solver.global_add((0, 0), [member.clone()]);
        solver.note_decision(0, "ignored");
        solver.note_decision(1, "inner");
        solver.rollback(inner);
        assert_eq!(*operand, Ty::Int);
        assert_eq!(solver.decision(0), Some("outer"));
        assert_eq!(solver.decision(1), None);
        assert_eq!(solver.shallow_ref(&Ty::Var(0)), &Ty::Var(1));
        assert_eq!(solver.adds, original);
        let inner = solver.begin();
        assert!(solver.bind(1, Ty::Bool));
        let other = solver.sets.push(SetVar::Root(vec![member.clone()]));
        assert!(solver.unify_set(&SetTy::Var(set), &SetTy::Var(other), None));
        assert!(solver.unify_set(&SetTy::Var(set), &SetTy::Global(1, 0), None));
        assert_eq!(solver.shallow_set(&SetTy::Var(set)), SetTy::Global(1, 0));
        assert_eq!(solver.adds.1[&(1, 0)], std::slice::from_ref(&member));
        solver.param_add(param, [member.clone()]);
        solver.global_add((1, 0), [member.clone()]);
        solver.note_decision(1, "kept");
        solver.commit(inner);
        assert_eq!(solver.decision(1), Some("kept"));
        assert_eq!(solver.shallow_ref(&Ty::Var(0)), &Ty::Bool);
        solver.rollback(outer);
        assert_eq!(solver.shallow_ref(&Ty::Var(0)), &Ty::Var(0));
        assert_eq!(solver.shallow_ref(&Ty::Var(1)), &Ty::Var(1));
        assert!(matches!(&solver.sets[set], SetVar::Root(ms) if ms.is_empty()));
        assert_eq!(solver.adds, original);
        assert!(matches!(&solver.sets[other], SetVar::Root(ms) if ms == &[member]));
        assert!(solver.tys[0].failed.is_none());
        assert!(solver.tys[1].failed.is_none());
        assert!(solver.decisions.is_empty());
        assert!(solver.undo.is_empty());
    }
}
