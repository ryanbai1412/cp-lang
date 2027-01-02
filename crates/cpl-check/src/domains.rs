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
    /// A signature reserves its domain before the top level evaluates the
    /// bounds. All signatures over the same axis share that evaluated key.
    pub(crate) signature_axis: Option<Box<DomId>>,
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
    /// `D.find(p)` on a domain struct with no fn `find`: its walk of positions answers (R04.2.20).
    pub(super) fn walks_for(&self, d: StructId, name: super::resolved::Called<'_>) -> bool {
        let s = self.items.s(d);
        super::member::member_of(&s.methods, name).is_none()
            && s.generics.is_empty()
            && self.is_domain(&Ty::Struct(d, Vec::new(), Vec::new()))
    }

    /// A name that is a domain: one declared in a body, or a type parameter used as one.
    /// A lookup can be speculative. Keep alias errors with the result until the
    /// caller actually reads this name as a domain.
    pub(super) fn domain_ty(&self, n: &str) -> Option<(Ty, Vec<Msg>)> {
        let sym = self.b.env.syms.of(self.syms, n);
        // A fn's own type parameter is nearer than any domain declared outside it.
        if let Some(p) = sym.and_then(|s| self.b.generics.iter().position(|g| *g == s)) {
            return Some((Ty::Param(p), Vec::new()));
        }
        // A local alias can name an axis even when no module item has that name.
        if let Some(t) = sym.and_then(|s| self.b.env.local_type(s)) {
            return (self.is_domain(t) || matches!(t, Ty::Param(_) | Ty::Error(_)))
                .then(|| (t.clone(), Vec::new()));
        }
        if let Some(t) = self.product_named(sym) {
            return Some((t, Vec::new()));
        }
        // A declared domain shadows a prelude alias of its name (R11.2.3).
        if let Some(Ty::Dom(i)) = sym.and_then(|s| self.b_doms().get(&s).cloned()) {
            return Some((Ty::Dom(i), Vec::new()));
        }
        // `type Cell = (Row, Col)` names the product domain too (R04.2.10).
        if let Some(decls::Named::Alias(id)) = self.named(self.b.module, n) {
            let (t, errors) = self.with_body_scope(|at| decls::alias_type(at, id, Vec::new()));
            // A failed expansion can lose the outer type itself. Keep the
            // declaration error rather than reporting the alias as unknown.
            let broken = !errors.is_empty() && self.tables.alias(id).generics.is_empty();
            return (broken || self.is_domain(&t)).then_some((t, errors));
        }
        // So does a struct that is a domain by its impl: a payload-free enum (R04.2.22).
        if let Some(decls::Named::Struct(s)) = self.named(self.b.module, n) {
            let t = Ty::Struct(s, Vec::new(), Vec::new());
            if self.items.s(s).generics.is_empty() && self.is_domain(&t) {
                return Some((t, Vec::new()));
            }
        }
        let primitive = decls::prim_type(n)?;
        self.is_domain(&primitive)
            .then_some((primitive, Vec::new()))
    }

    /// A position in a newly named domain has lost the operations of the
    /// original type. Show the alias using the spelling in its declaration.
    pub(super) fn position_alias_help(&self, ty: &Ty) -> Option<String> {
        let Ty::Dom(id) = self.shallow_ref(ty) else {
            return None;
        };
        let next::Decl::Domain(decl) = self.bodies.item(&id.item)?.decl()? else {
            return None;
        };
        let def = decl.size()?;
        if let next::Expr::Generic(g) = &def {
            let base = super::member::bare_name(&g.base()?)?;
            self.struct_named(self.b.module, &base)?;
        } else if let next::Expr::Field(f) = &def {
            self.shapes.member(self.syms.get(f.name()?.text())?)?;
        } else {
            return None;
        }
        let name = decl.name()?;
        let original = def.syntax().text();
        Some(format!(
            "`domain {name}` creates fresh positions. To keep the operations of `{original}`, write `type {name} = {original}`",
            name = name.text()
        ))
    }

    /// The signatures' ranges whose last read is the top-level `let` of `item`, filled after
    /// it, once for the whole run (R02.10.3).
    pub(super) fn top_ranges_after(&mut self, item: &ItemId, out: &mut Vec<TStmt>) {
        let items = self.items;
        for tr in items.ranges_after(item) {
            let Some(range) = ast_at::<next::RangeExpr>(self.bodies, &tr.range) else {
                continue;
            };
            let back = std::mem::replace(&mut self.b.item, tr.at.item.clone());
            if let Some(d) = &tr.axis {
                let expr = next::Expr::Range(range);
                if let Some(Ty::Dom(key)) = self.value_axis(&expr, tr.at.span, out) {
                    self.sticky.domains[d] = self.sticky.domains[&key].clone();
                    self.sticky.domains[d].signature_axis = Some(Box::new(key));
                    self.sticky.dom_rows.extend(self.items.dom_rows(d));
                }
            } else {
                self.value_range_as(&range, Some(&tr.at), out);
            }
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
                VarRef::Named(cpl_ty::ty::Named::Top(t)) => {
                    self.tops.globals[self.top_global(*t)?].fixed
                }
                VarRef::Named(cpl_ty::ty::Named::Const(_)) => false,
            };
            if !fixed {
                return None;
            }
            if let VarRef::Global(g) = v {
                if let Some(t) = self.top_binding(*g) {
                    return Some(End::Let(VarRef::Named(cpl_ty::ty::Named::Top(t))));
                }
            }
            return Some(End::Let(*v));
        }
        if let TK::Call {
            f,
            recv: Some(r),
            args,
        } = &e.kind
        {
            let fd = self.items.f(f.decl);
            let TArg::Value(_, r) = r.as_ref() else {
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
    /// Signature axes have reserved keys. A body can name the same axis
    /// independently when both ends refer to the same immutable bindings.
    pub(super) fn same_domain(&self, x: &DomId, y: &DomId) -> bool {
        let sticky = &self.sticky;
        if sticky.domains.evaluated(x) == sticky.domains.evaluated(y) {
            return true;
        }
        sticky
            .fresh_eq
            .iter()
            .any(|(a, b)| (a, b) == (x, y) || (a, b) == (y, x))
    }
    /// The domain of an axis over the same ends declared in a block being checked.
    pub(super) fn axis_in_scope(&self, a: &Axis) -> Option<DomId> {
        (self.b.env.block_doms.iter())
            .find(|d| self.sticky.domains[*d].axis.as_ref() == Some(a))
            .cloned()
            .or_else(|| {
                if self.top_code() {
                    return None;
                }
                self.sticky.domains.iter().find_map(|(_, info)| {
                    let key = info.signature_axis.as_deref()?;
                    (info.axis.as_ref() == Some(a)).then(|| key.clone())
                })
            })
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
    signature_axis: None,
};

impl DomInfo {
    /// Whether this is what an undeclared domain reads as: nameless, with no ends.
    pub fn undeclared(&self) -> bool {
        *self == UNDECLARED
    }
}

impl Domains {
    /// Only declaration keys can stand for a runtime axis in a signature.
    pub(super) fn evaluated<'a>(&'a self, key: &'a DomId) -> &'a DomId {
        if key.body.is_some() {
            return key;
        }
        self[key].signature_axis.as_deref().unwrap_or(key)
    }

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
