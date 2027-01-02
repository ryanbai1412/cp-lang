//! A transfer removes an owned value or field until its next store (R05.5).
use super::{root, Keep, Var};
use crate::check::{
    moves_whole,
    place::{field_path, Step},
    whole,
};
use cpl_base::msg::Msg;
use cpl_ir::ir::{Expr, FuncKey, Place, EK};
use cpl_ty::ty::Ty;
use std::collections::{BTreeMap, BTreeSet};

/// A join keeps every path that may be missing on arrival. Keep the move
/// site with the path so a diagnostic points at the relevant sibling.
#[derive(Clone, PartialEq, Eq)]
enum Taken {
    Whole(u32),
    Fields(BTreeMap<Vec<Step>, u32>),
}

type Moved = BTreeMap<Var, Taken>;

impl Taken {
    /// Whether this adds any missing paths. A whole move subsumes every field.
    fn include(&mut self, other: Taken) {
        let Taken::Fields(fields) = self else {
            return;
        };
        let Taken::Fields(more) = other else {
            *self = other;
            return;
        };
        for (path, site) in more {
            fields.entry(path).or_insert(site);
        }
    }

    fn conflict(&self, path: impl FnOnce() -> Vec<Step>) -> Option<u32> {
        match self {
            Taken::Whole(at) => Some(*at),
            Taken::Fields(fields) => {
                let read = path();
                fields.iter().find_map(|(path, &at)| {
                    (path.starts_with(&read) || read.starts_with(path)).then_some(at)
                })
            }
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Missing {
    moved: Moved,
    /// A closure used after one of its captures moved reports the transfer site.
    captured: BTreeSet<(Var, Var, u32)>,
    /// An operand staged by the checker transfers its original binding at the call.
    aliases: BTreeMap<Var, Var>,
}

impl Missing {
    pub(super) fn join(&mut self, other: Self) {
        use std::collections::btree_map::Entry;
        for (v, taken) in other.moved {
            match self.moved.entry(v) {
                Entry::Vacant(slot) => {
                    slot.insert(taken);
                }
                Entry::Occupied(mut slot) => slot.get_mut().include(taken),
            }
        }
        self.captured.extend(other.captured);
        self.aliases.retain(|l, v| other.aliases.get(l) == Some(v));
    }

    pub(super) fn reset(&mut self, v: Var) {
        self.moved.remove(&v);
        self.captured.retain(|&(holder, ..)| holder != v);
        self.aliases.remove(&v);
    }
}

impl Keep<'_> {
    /// The variable `v` stands for: itself, or what a temp holding its copy saved.
    fn source(&self, v: Var) -> Var {
        self.missing.aliases.get(&v).copied().unwrap_or(v)
    }
    /// Only the file body owns top-level bindings (R05.11.1).
    fn movable(&self, v: Var) -> bool {
        match v {
            Var::Local(l) => {
                !self.f.temps.get(l).copied().unwrap_or(true)
                    && !self.f.is_lent(l)
                    && !self.nonowning.contains(&l)
                    && self.b.stores(&self.f.locals[l])
            }
            Var::Global(g) => {
                (matches!(self.f.key, FuncKey::Main) || self.case_globals.contains(&g))
                    && self.b.row(g).is_some_and(|r| !r.temp)
                    && self.b.global(g).is_some_and(|t| self.b.stores(t))
            }
        }
    }

    /// File temporaries use global assignments, local temporaries use lets.
    /// Both save an operand until the call determines whether it moves.
    pub(super) fn bind_move(&mut self, dest: Var, e: &Expr<Ty>) {
        let temp = match dest {
            Var::Local(l) => self.f.temps.get(l).copied().unwrap_or(false),
            Var::Global(g) => self.b.row(g).is_some_and(|r| r.temp),
        };
        if temp {
            self.missing.reset(dest);
            if matches!(e.kind, EK::Pass(..)) {
                return;
            }
            if let EK::Copy(p) = &e.kind {
                if let Some(v) = whole(self.b, p) {
                    self.missing.aliases.insert(dest, self.source(v));
                    return;
                }
            }
        }
        self.transfer(e);
        self.missing.reset(dest);
    }

    pub(super) fn refill(&mut self, p: &Place<Ty>, e: &Expr<Ty>) {
        // File-level lets lower to global stores. Local stores into a
        // branch result transfer the value on that edge, before the join.
        if let Place::Global(g) = p {
            self.bind_move(Var::Global(*g), e);
            return;
        }
        self.transfer(e);
        match p {
            Place::Local(_) | Place::Global(_) | Place::Named(_) => {
                if let Some(v) = root(self.b, p) {
                    self.missing.reset(v);
                }
            }
            Place::Field(..) if self.refills(p) => {}
            Place::Field(..)
            | Place::Walked(..)
            | Place::Variant(..)
            | Place::Deref(_)
            | Place::Slot(..)
            | Place::Through(_) => self.available(p, e.site),
        }
    }

    pub(super) fn transfer(&mut self, e: &Expr<Ty>) {
        self.take_whole(moves_whole(self.b, e), e.site);
    }

    pub(super) fn field_transfer(&mut self, x: &Expr<Ty>) {
        self.transfer(x);
        if let EK::Copy(p) | EK::Move(p) | EK::Pass(p, false, _) = &x.kind {
            self.take_path(p, &x.ty, x.site);
        }
    }

    /// Bindings and owned call arguments transfer the same source variable.
    pub(super) fn take_whole(&mut self, var: Option<Var>, site: u32) {
        let v = var.map(|v| self.source(v));
        if let Some(v) = v.filter(|&v| self.movable(v)) {
            let at = if site == 0 { self.near } else { site };
            let log = self.b.log.at(&self.f.name);
            cpl_base::ev!(
                log,
                Own,
                Debug,
                "move",
                var = crate::check::var_name(self.b, self.f, v),
                site = at
            );
            self.missing.moved.insert(v, Taken::Whole(at));
            self.capture_move(v, at);
        }
    }
    /// Field path `p` of an owned local taken into a struct field: the path moves, and the
    /// local is gone as a whole until refilled, while its other fields stay readable.
    fn take_path(&mut self, p: &Place<Ty>, ty: &Ty, site: u32) {
        let Some((v, path)) = field_path(self.b, p) else {
            return;
        };
        let v = self.source(v);
        if path.is_empty() || !self.b.stores(ty) || !self.movable(v) {
            return;
        }
        let at = if site == 0 { self.near } else { site };
        let log = self.b.log.at(&self.f.name);
        cpl_base::ev!(
            log,
            Own,
            Debug,
            "move path",
            var = crate::check::var_name(self.b, self.f, v),
            site = at
        );
        let taken = self
            .missing
            .moved
            .entry(v)
            .or_insert_with(|| Taken::Fields(BTreeMap::new()));
        if let Taken::Fields(fields) = taken {
            fields.insert(path, at);
        }
    }
    /// Writing a field restores its entire subtree. A missing ancestor
    /// still prevents the assignment from reaching the field.
    fn refills(&mut self, p: &Place<Ty>) -> bool {
        let Some((v, path)) = field_path(self.b, p) else {
            return false;
        };
        let v = self.source(v);
        let Some(Taken::Fields(fields)) = self.missing.moved.get_mut(&v) else {
            return false;
        };
        if fields
            .keys()
            .any(|moved| moved.len() < path.len() && path.starts_with(moved))
        {
            return false;
        }
        let before = fields.len();
        fields.retain(|moved, _| !moved.starts_with(&path));
        let restored = fields.len() != before;
        if fields.is_empty() {
            self.missing.moved.remove(&v);
        }
        restored
    }
    /// Only the file body can move a global. A callee borrows any global
    /// it touches, even through another function (R05.11.1).
    pub(super) fn call_globals(&mut self, touch: &crate::check::reach::Touch, site: u32) {
        if !self.main || self.missing.moved.range(Var::Global(0)..).next().is_none() {
            return;
        }
        for place in touch.reads.iter().chain(&touch.writes) {
            if matches!(place.var, Var::Global(_)) {
                self.check_moved(place.var, site, || {
                    place.fields().map(Step::Field).collect()
                });
            }
        }
    }

    fn capture_move(&mut self, v: Var, at: u32) {
        for (&holder, touch) in &self.conflicts.vals {
            if holder != v && touch.reads.iter().chain(&touch.writes).any(|p| p.var == v) {
                self.missing.captured.insert((holder, v, at));
            }
        }
    }
    fn use_closure(&mut self, c: Var, site: u32) {
        let hit = self
            .missing
            .captured
            .extract_if(.., |&(holder, ..)| holder == c)
            .collect::<Vec<_>>();
        for (_, v, at) in hit {
            // As in check_moved, diagnose a move once. Calling the closure
            // also visits the globals it reaches, including this capture.
            if matches!(self.missing.moved.get(&v), Some(Taken::Whole(site)) if *site == at) {
                self.missing.moved.remove(&v);
            }
            let (n, bn) = (
                crate::check::var_name(self.b, self.f, v),
                crate::check::var_name(self.b, self.f, c),
            );
            let log = self.b.log.at(&self.f.name);
            cpl_base::ev!(
                log,
                Own,
                Debug,
                "conflict.captured",
                var = n.as_str(),
                by = bn.as_str(),
                site = at
            );
            let mut m = Msg::verdict(
                cpl_diag::codes::MOVED_WHILE_CAPTURED,
                format!("{n} is moved here while {bn}, which uses it, is still used"),
            );
            let site = if site == 0 { self.near } else { site };
            if let Some(u) = self.f.sites.get(site as usize) {
                m.labels.push((u.clone(), format!("{bn} is used here")));
            }
            let at = self.f.sites.get(at as usize).cloned();
            self.move_error(at.map_or(m.clone(), |at| Msg::at(at, m)));
        }
    }
    pub(super) fn available(&mut self, p: &Place<Ty>, site: u32) {
        let Some(v) = root(self.b, p).map(|v| self.source(v)) else {
            return;
        };
        self.use_closure(v, site);
        let b = self.b;
        self.check_moved(v, site, || {
            field_path(b, p).map(|(_, path)| path).unwrap_or_default()
        });
    }

    fn move_error(&mut self, msg: Msg) {
        if !self.move_errors.contains(&msg) {
            self.move_errors.push(msg);
        }
    }
    fn check_moved(&mut self, v: Var, site: u32, path: impl FnOnce() -> Vec<Step>) {
        let Some(moved_at) = self
            .missing
            .moved
            .get(&v)
            .and_then(|taken| taken.conflict(path))
        else {
            return;
        };
        self.missing.moved.remove(&v);
        let name = match v {
            Var::Local(l) => self.f.names.get(l).cloned(),
            Var::Global(g) => self.b.row(g).map(|r| r.name.clone()),
        };
        let name = name.unwrap_or_default();
        let site = if site == 0 { self.near } else { site };
        let mut m = Msg::verdict(
            cpl_diag::codes::USE_AFTER_MOVE,
            format!("`{name}` is used here after it was moved"),
        );
        let ty = match v {
            Var::Local(l) => self.f.locals.get(l),
            Var::Global(g) => self.b.global(g),
        };
        // Fn values have no `Clone` (R05.10.16).
        m.help = Some(if matches!(ty, Some(Ty::Fn(..) | Ty::Clo(_))) {
            "a closure that owns its heap captures only moves; make a second closure, or capture without `move` to lend them".to_string()
        } else {
            format!("write `{name}.clone()` where it moved to keep both")
        });
        if let Some(at) = self
            .f
            .sites
            .get(moved_at as usize)
            .filter(|_| moved_at != site)
        {
            m.labels.push((at.clone(), format!("`{name}` moved here")));
        }
        let at = self.f.sites.get(site as usize).cloned();
        self.move_error(at.map_or(m.clone(), |at| Msg::at(at, m)));
    }
}
