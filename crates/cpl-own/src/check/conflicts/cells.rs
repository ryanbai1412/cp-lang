//! Two cells of one container in use at once, one of them written, may be one element unless
//! their keys are known to differ (R05.8.2): a lender's `with` regions nest, and a condition
//! (`if i != j`) proves keys apart until either is assigned.
use super::{Conflicts, Pl};
use crate::check::unequal::unequal;
use crate::check::{root, var_name, Var};
use crate::shape::Shape;
use crate::Root;
use cpl_diag::codes;
use cpl_ir::ir::{Arg, Expr, Place, Stmt, EK};
use cpl_ty::ty::Ty;
use std::collections::BTreeSet;

/// The key a cell is at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Key {
    Lit(i64),
    At(Var),
    Unknown,
}

/// A cell a lender's region lends: of which container, at which key, and whether for writing.
#[derive(Clone, Debug)]
pub(super) struct Cell {
    of: Pl,
    key: Key,
    writes: bool,
}

/// Whether `p` is in a cell of some container.
pub(super) fn in_cell(p: &Place<Ty>) -> bool {
    match p {
        Place::Slot(..) => true,
        Place::Field(q, _) | Place::Variant(q, _) | Place::Deref(q) | Place::Through(q) => {
            in_cell(q)
        }
        Place::Local(_) | Place::Global(_) | Place::Named(_) => false,
    }
}

fn var(r: Root) -> Var {
    match r {
        Root::Local(l) => Var::Local(l),
        Root::Global(g) => Var::Global(g),
    }
}

impl Conflicts<'_> {
    /// The cell a lender's region over `args` lends: its container place and its key argument.
    pub(super) fn cell(&self, args: &[Arg<Ty>]) -> Option<Cell> {
        let (p, writes) = args.iter().find_map(|a| match a {
            Arg::Lend(p) => Some((p, true)),
            Arg::View(p) => Some((p, false)),
            Arg::Value(_) => None,
        })?;
        let key = (args.iter())
            .find_map(|a| match a {
                Arg::Value(x) => Some(self.key(x)),
                Arg::Lend(_) | Arg::View(_) => None,
            })
            .unwrap_or(Key::Unknown);
        Some(Cell {
            of: super::pl(self.b, p)?,
            key,
            writes,
        })
    }
    fn key(&self, x: &Expr<Ty>) -> Key {
        if let EK::Int(n) = &x.kind {
            return Key::Lit(*n);
        }
        let (EK::Copy(p) | EK::Pass(p, ..)) = &x.kind else {
            return Key::Unknown;
        };
        match p {
            Place::Local(_) | Place::Global(_) | Place::Named(_) => {
                root(self.b, p).map_or(Key::Unknown, Key::At)
            }
            Place::Field(..)
            | Place::Variant(..)
            | Place::Deref(_)
            | Place::Through(_)
            | Place::Slot(..) => Key::Unknown,
        }
    }
    /// Cell `c` lent at `site` inside the regions of `self.cells`: E0601 if it may be one of
    /// theirs and either writes.
    pub(super) fn lend_cell(&mut self, site: u32, c: &Cell) {
        let apart = |x: Var, y: Var| self.ne.contains(&(x, y)) || self.ne.contains(&(y, x));
        let same = |a: Key, b: Key| match (a, b) {
            (Key::Lit(x), Key::Lit(y)) => x == y,
            (Key::At(x), Key::At(y)) => x == y || !apart(x, y),
            (Key::Unknown, _)
            | (_, Key::Unknown)
            | (Key::Lit(_), Key::At(_))
            | (Key::At(_), Key::Lit(_)) => true,
        };
        let hit = (self.cells.iter())
            .any(|o| (o.writes || c.writes) && o.of.overlaps(&c.of) && same(o.key, c.key));
        if hit {
            let n = var_name(self.b, self.f, c.of.var);
            let log = self.b.log.at(&self.f.name);
            cpl_base::ev!(
                log,
                Own,
                Debug,
                "conflict.cells",
                var = n.as_str(),
                site = site
            );
            self.err_as(
                codes::LENT_TWICE,
                site,
                format!(
                    "{n} is lent twice, once for writing: its two cells may be one element; \
                     lend them where their keys are known to differ (`if i != j`)"
                ),
            );
        }
    }
    /// R05.8.1: a call is one access to its arguments, so a place lent to it for writing must
    /// not also be passed to it, lent or read. A cell's place is its whole container, which
    /// `lend_cell` keys instead.
    pub(super) fn twice_in_call(&mut self, site: u32, args: &[Arg<Ty>]) {
        let mut seen: Vec<(Pl, bool)> = Vec::new();
        for a in args {
            let (p, writes) = match a {
                Arg::Lend(p) => (p, true),
                Arg::View(p) => (p, false),
                // A heap place passed is read for the call, as a view is (R4).
                Arg::Value(Expr {
                    kind: EK::Pass(p, ..),
                    ty,
                    ..
                }) if !self.b.plain(ty) => (p, false),
                Arg::Value(_) => continue,
            };
            let Some(q) = (!in_cell(p)).then(|| super::pl(self.b, p)).flatten() else {
                continue;
            };
            let hit = (seen.iter()).find(|(o, w)| (writes || *w) && o.overlaps(&q));
            if let Some(&(_, w)) = hit {
                let n = var_name(self.b, self.f, q.var);
                let how = match writes && w {
                    true => "lent for writing twice in the same call",
                    false => "lent for writing and also passed in the same call",
                };
                let log = self.b.log.at(&self.f.name);
                cpl_base::ev!(
                    log,
                    Own,
                    Debug,
                    "conflict.args",
                    var = n.as_str(),
                    site = site
                );
                self.err_as(codes::LENT_TWICE, site, format!("{n} is {how}"));
            }
            seen.push((q, writes));
        }
    }
    /// The pairs condition `c` proves unequal where it holds and where it fails.
    pub(super) fn unequal(c: &Expr<Ty>) -> (Proved, Proved) {
        let u = unequal(c);
        let pair = |p: Option<(Root, Root)>| p.map(|(x, y)| (var(x), var(y)));
        (pair(u.holds), pair(u.fails))
    }
    /// Forgets what is proved about `v`, which changes.
    pub(super) fn forget(&mut self, v: Var) {
        self.ne.retain(|&(x, y)| x != v && y != v);
    }
    /// The variables `b` binds or assigns.
    pub(super) fn assigned(&self, b: &[Stmt<Ty>], out: &mut BTreeSet<Var>) {
        for s in b {
            match s {
                Stmt::Let(l, _) => {
                    out.insert(Var::Local(*l));
                }
                Stmt::Assign(p, _) => out.extend(root(self.b, p)),
                Stmt::If(_, a, b) | Stmt::Loop(a, b, _) => {
                    self.assigned(a, out);
                    self.assigned(b, out);
                }
                Stmt::Switch(_, arms) => arms.iter().for_each(|a| self.assigned(a, out)),
                Stmt::Region { var, body, .. } => {
                    out.insert(Var::Local(*var));
                    self.assigned(body, out);
                }
                Stmt::Return(_)
                | Stmt::Yield(_)
                | Stmt::Expr(_)
                | Stmt::Fact(_)
                | Stmt::Event(_)
                | Stmt::Break
                | Stmt::Continue
                | Stmt::Check { .. }
                | Stmt::LendOut(_)
                | Stmt::Drop(_) => {}
            }
        }
    }
}

/// A pair of vars a condition proves unequal, if any.
type Proved = Option<(Var, Var)>;
