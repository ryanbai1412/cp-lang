//! The domains a check knows: each one's slots, what a message calls it, and an array axis's
//! ends, by which one written again is the same domain.

use super::*;
use cpl_items::syntax_ref::ast_at;

#[derive(Clone, PartialEq)]
pub struct DomInfo {
    pub name: String,
    /// The variable that holds its size.
    pub len: VarRef,
    /// The variable that holds the integer of its first position.
    pub lo: VarRef,
    /// The literal start, even when the other end is dynamic. A lower
    /// bound from the start's type (`within`) is not an exact value.
    pub start: Option<i64>,
    /// The least integer its first position can be and the greatest its last can be, when
    /// the types of its ends say: an integer literal outside these is never a position.
    pub within: (Option<i64>, Option<i64>),
    pub owner: Option<FnId>,
    /// How many positions it has, when both its ends are constants.
    pub count: Option<i64>,
    /// Its ends are characters, its positions their codes: `L(c)` takes a `Char` and `Char(l)`
    /// gives one back (R04.2.24).
    pub chars: bool,
    /// It is declared by a count alone (`domain E = [m]`), so `io.base` shifts it (R10.2.2).
    pub counted: bool,
    /// What a message calls it. Any but `Shown::Name` is an array axis's or a list's range,
    /// which no declaration names: its positions are plain `Int`s (R04.3.4).
    pub shown: Shown,
    /// An array axis's ends, when each reads only literals and `let` bindings: the axis written
    /// again over them in scope is this domain (R04.2.25, decision 255).
    pub(crate) axis: Option<Axis>,
}

/// What a message calls a domain.
#[derive(Clone, PartialEq)]
pub enum Shown {
    Name,
    /// An anonymous domain's ends as written (`0..n`), when each is a literal or a name.
    Ends(String),
    /// An anonymous domain whose ends only the run knows.
    RunTimeEnds,
}

impl DomInfo {
    /// Whether no declaration names it: an array axis's or a list's range.
    pub fn anonymous(&self) -> bool {
        !matches!(self.shown, Shown::Name)
    }
    /// What a message calls it: its name, or an anonymous domain's ends as written, or what
    /// it is when only the run knows them.
    pub fn shown(&self) -> String {
        match &self.shown {
            Shown::Name => self.name.clone(),
            Shown::Ends(ends) => ends.clone(),
            Shown::RunTimeEnds => "a range with run-time ends".into(),
        }
    }
}

/// An array axis with value ends, by those ends and whether the last is in it.
#[derive(Clone, PartialEq)]
pub(crate) struct Axis(pub(crate) End, pub(crate) End, pub(crate) bool);

/// An axis end that holds one value wherever the axis is written again in scope.
#[derive(Clone, PartialEq)]
pub(crate) enum End {
    Int(i64),
    Let(VarRef),
    Bin(BinOp, Box<End>, Box<End>),
    /// A getter with no contexts read off a fixed end: `s.len` of a `let s`.
    Get(cpl_ty::ty::FnId, Box<End>),
}

impl Infer<'_> {
    /// The signatures' ranges whose last read is the top-level `let` of `item`, filled after
    /// it, once for the whole run (R02.10.3).
    pub(super) fn top_ranges_after(&mut self, item: &ItemId, out: &mut Vec<TStmt>) {
        let items = self.items;
        for tr in items.ranges_after(item) {
            let Some(range) = ast_at::<next::RangeExpr>(self.bodies, &tr.range) else {
                continue;
            };
            let back = std::mem::replace(&mut self.b.item, tr.at.item.clone());
            self.value_range_as(&range, Some(&tr.at), out);
            self.b.item = back;
        }
    }
    /// The end `e` as an axis key: a literal, a `let` binding, a getter of one, or `+`, `-` or
    /// `*` of those. Any
    /// other end, a `var` included, can differ between two spellings, so its axis is its own.
    pub(super) fn end_of(&self, e: &TExpr) -> Option<End> {
        if let TK::Int(n) = &e.kind {
            return Some(End::Int(*n));
        }
        if let TK::Var(v) = &e.kind {
            let fixed = match v {
                VarRef::Local(id) => self.b.env.locals[*id].fixed,
                VarRef::Global(id) => self.tops.globals[*id].fixed,
                VarRef::Named(_) => false,
            };
            return fixed.then_some(End::Let(*v));
        }
        if let TK::Call {
            f,
            recv: Some(r),
            args,
        } = &e.kind
        {
            let fd = self.items.f(f.decl);
            let TArg::Value(r) = r.as_ref() else {
                return None;
            };
            if !(fd.getter && fd.uses.is_empty() && args.is_empty()) {
                return None;
            }
            return Some(End::Get(f.decl, Box::new(self.end_of(r)?)));
        }
        if let TK::Bin(op @ (BinOp::Add | BinOp::Sub | BinOp::Mul), a, b) = &e.kind {
            let (a, b) = (self.end_of(a)?, self.end_of(b)?);
            return Some(End::Bin(*op, Box::new(a), Box::new(b)));
        }
        None
    }
    /// The domain of an axis over the same ends declared in a block being checked.
    pub(super) fn axis_in_scope(&self, a: &Axis) -> Option<DomId> {
        (self.b.env.block_doms.iter())
            .find(|d| self.sticky.domains[*d].axis.as_ref() == Some(a))
            .cloned()
    }
}

/// The domains a check knows, by key. One the check has not declared yet reads as nameless,
/// with no ends: a top-level domain before its statement runs.
#[derive(Clone, Default, PartialEq)]
pub struct Domains(std::collections::BTreeMap<DomId, DomInfo>);

static UNDECLARED: DomInfo = DomInfo {
    name: String::new(),
    len: VarRef::Global(usize::MAX),
    lo: VarRef::Global(usize::MAX),
    within: (None, None),
    owner: None,
    count: None,
    start: None,
    chars: false,
    counted: false,
    shown: Shown::Name,
    axis: None,
};

impl DomInfo {
    /// Whether this is what an undeclared domain reads as: nameless, with no ends.
    pub fn undeclared(&self) -> bool {
        *self == UNDECLARED
    }
}

impl Domains {
    pub fn get(&self, k: &DomId) -> Option<&DomInfo> {
        self.0.get(k)
    }
    /// Each domain, in the keys' order.
    /// Adds the domains another check declared or settled.
    pub fn extend(&mut self, more: impl IntoIterator<Item = (DomId, DomInfo)>) {
        self.0.extend(more);
    }
    pub fn iter(&self) -> impl Iterator<Item = (&DomId, &DomInfo)> {
        self.0.iter()
    }
    /// The domains a check declared or settled since `before`: what one body's answer owns.
    pub fn since(&self, before: &Domains) -> Vec<(DomId, DomInfo)> {
        (self.0.iter())
            .filter(|(k, v)| match before.0.get(*k) {
                Some(b) => b != *v,
                None => !v.undeclared(),
            })
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }
}

impl std::ops::Index<&DomId> for Domains {
    type Output = DomInfo;
    fn index(&self, k: &DomId) -> &DomInfo {
        self.0.get(k).unwrap_or(&UNDECLARED)
    }
}

impl std::ops::Index<&&DomId> for Domains {
    type Output = DomInfo;
    fn index(&self, k: &&DomId) -> &DomInfo {
        &self[*k]
    }
}

impl std::ops::IndexMut<&DomId> for Domains {
    fn index_mut(&mut self, k: &DomId) -> &mut DomInfo {
        self.0
            .entry(k.clone())
            .or_insert_with(|| UNDECLARED.clone())
    }
}

impl std::ops::IndexMut<&&DomId> for Domains {
    fn index_mut(&mut self, k: &&DomId) -> &mut DomInfo {
        &mut self[*k]
    }
}
