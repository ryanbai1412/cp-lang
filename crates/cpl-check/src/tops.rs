//! The top level's state while its body is checked: its globals, slots and ranges.

use super::*;

/// The top level's values, slots and ranges: part of its `Answer` (5.1a).
pub(super) struct Tops {
    /// The ordered items of the top-level body, each with its own source coordinates.
    pub(super) order: Vec<ItemId>,
    /// Each top-level value's item and name, in `top_values` order: the global a `let` fills.
    pub(super) top_keys: Vec<(
        ItemId,
        Sym,
        cpl_ty::ty::TopValueId,
        Option<cpl_base::ids::NodeRef>,
    )>,
    /// A top-level domain a top-level statement named before the line declaring it.
    pub(super) early: Option<(DomId, Span)>,
    pub(super) globals: Vec<Local>,
    pub(super) global_names: std::collections::BTreeMap<String, LocalId>,
    /// The global each top-level value (`Decls::top_values`, by `TopValueId`) binds, made before
    /// any body is checked so a fn's range type may end at it wherever the fn is (R02.10.3).
    pub(super) top_slots: Vec<LocalId>,
    /// How many globals hold fresh domains' ends, which come first (`Checker::fresh_dom`).
    pub(super) fresh_slots: usize,
    /// Whether each top-level value's `let` has bound its global, even to `Error`.
    pub(super) top_filled: Vec<bool>,
    /// The signatures' ranges ending at top-level `let`s, each by where it is written, as the
    /// top level fills them (R02.10.3).
    pub(super) top_ranges: std::collections::BTreeMap<SourceId, RangeInfo>,
    /// A body's top-level values read by key (`Keyed::by_key`): each one's global here, and its
    /// written type, loaded as the body names it.
    pub(super) named: std::collections::BTreeMap<
        cpl_ty::ty::TopValueId,
        (LocalId, Option<cpl_base::ids::NodeRef>),
    >,
}

impl Tops {
    pub(super) fn new(
        top_values: &[cpl_items::decls::TopValue],
        keyed: &dyn Keyed,
        syms: &dyn cpl_items::sym::SymLookup,
    ) -> Tops {
        Tops {
            order: Vec::new(),
            globals: (top_values.iter())
                .map(|t| (keyed.global(t.id)).unwrap_or_else(|| top_global(syms, t)))
                .collect(),
            global_names: Default::default(),
            top_slots: (0..top_values.len()).collect(),
            fresh_slots: 0,
            top_filled: vec![false; top_values.len()],
            top_keys: (top_values.iter())
                .map(|t| (t.item.clone(), t.name, t.id, t.spelled.clone()))
                .collect(),
            top_ranges: Default::default(),
            named: Default::default(),
            early: Default::default(),
        }
    }
    /// A static slot for a result's `domain C` end (R02.9.4), one per declaration site, placed
    /// before the top-level values' globals so adding one renumbers none (items.md I4c).
    pub(super) fn fresh_slot(&mut self, role: &str) -> VarRef {
        let at = self.fresh_slots;
        self.fresh_slots += 1;
        self.top_slots.iter_mut().for_each(|g| *g += 1);
        let local = Local {
            binds: None,
            name: role.to_string(),
            ty: Ty::Int,
            top: true,
            mutable: true,
            fixed: false,
            let_at: None,
            synthetic: true,
            temp: true,
        };
        self.globals.insert(at, local);
        VarRef::Global(at)
    }
}

impl Infer<'_> {
    /// Later shadowing cannot rebind an existing capture. Only a repeated name
    /// needs file order; a forward reference keeps its ordinary top-level lookup.
    pub(super) fn captured_top(&self, name: Sym) -> Option<cpl_items::decls::TopValue> {
        let mut bindings = self.names.top_bindings(name);
        if bindings.len() > 1 {
            let items = self.bodies.file_items(&self.b.item);
            let before = items.iter().take_while(|(id, _)| id != &self.b.item);
            let mut visible = 0;
            for (id, _) in before {
                while bindings.get(visible).is_some_and(|v| v.item == *id) {
                    visible += 1;
                }
            }
            if visible > 0 {
                bindings.truncate(visible);
            }
        }
        bindings.pop()
    }

    /// Loads each top-level value the current item's text names (an `Ident` anywhere in it, a
    /// `{x}` in a string too), for a body that reads them by key (`Keyed::by_key`).
    pub(super) fn load_tops(&mut self, module: ModId) {
        if !self.keyed.by_key() || module != self.program.module {
            return;
        }
        let Some(item) = self.bodies.item(&self.b.item) else {
            return;
        };
        let names: std::collections::BTreeSet<String> = (item.syntax().tokens())
            .filter(|t| t.kind() == cpl_syntax::TokenKind::Ident)
            .map(|t| t.text().to_string())
            .collect();
        for n in names {
            let sym = self.syms.get(&n);
            if let Some(v) = sym.and_then(|s| self.captured_top(s)) {
                self.load_top(v.id, v.spelled);
            }
        }
    }
    /// Loads top-level value `t`'s global as the top level's check left it (`Keyed::global`).
    pub(super) fn load_top(
        &mut self,
        t: cpl_ty::ty::TopValueId,
        spelled: Option<cpl_base::ids::NodeRef>,
    ) {
        if !self.keyed.by_key() || self.tops.named.contains_key(&t) {
            return;
        }
        if let Some(row) = self.keyed.global(t) {
            self.tops.globals.push(row);
            self.tops
                .named
                .insert(t, (self.tops.globals.len() - 1, spelled));
        }
        if let Some(read) = self.keyed.top_of(t) {
            self.read_top(&read);
        }
    }
    /// The fresh domains a fn's result `ret` binds, whose ends the fn sets (R02.9.3).
    pub(super) fn load_fresh_in(&mut self, ret: &Ty) {
        let mut held = Vec::new();
        super::domain::doms_in(ret, &mut held);
        let held: Vec<&DomId> = held.iter().filter(|c| self.doms.fresh_dom(c)).collect();
        self.load_fresh(&held);
    }
    /// Fresh domains `cs`, for a body that reads by key and so declared none: each one's name,
    /// and its ends read by key from the top level's globals (R02.9.4).
    pub(super) fn load_fresh(&mut self, cs: &[&DomId]) {
        for &c in cs {
            if !self.keyed.by_key() || self.sticky.domains.get(c).is_some() {
                continue;
            }
            let Some(name) = self.doms.fresh_name(c) else {
                continue;
            };
            let [lo, len] = ["$lo", "$len"].map(|role| fresh_key(c, role));
            for (key, role) in [(lo, "$lo"), (len, "$len")] {
                if self.keyed.global(key).is_none() && !self.tops.named.contains_key(&key) {
                    let local = Local {
                        binds: Some(key),
                        name: role.to_string(),
                        ty: Ty::Int,
                        top: true,
                        mutable: true,
                        fixed: false,
                        let_at: None,
                        synthetic: true,
                        temp: true,
                    };
                    self.tops.globals.push(local);
                    self.tops
                        .named
                        .insert(key, (self.tops.globals.len() - 1, None));
                }
                self.load_top(key, None);
            }
            let end = |t| VarRef::Named(cpl_ty::ty::Named::Top(t));
            self.sticky.domains[c] = DomInfo {
                name,
                len: end(len),
                lo: end(lo),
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
        }
    }
    /// A top-level domain's end slot keyed by the statement that makes it, so a later body names
    /// it as `Named::Top` and a new top-level value renumbers none it reads (items.md I4c).
    pub(super) fn key_top_slot(&mut self, slot: VarRef, name: &str, role: &str) {
        let VarRef::Global(g) = slot else { return };
        let key = (self.top_owner().0, name, role);
        let id = cpl_ty::ty::TopValueId(cpl_base::ids::ItemNo::of_key(TOP_SLOT_SALT, &key));
        self.tops.globals[g].binds = Some(id);
    }
    /// Stable identity shared by a top-level binding and bodies that capture it.
    pub(super) fn top_binding(&self, g: usize) -> Option<cpl_ty::ty::TopValueId> {
        let i = self.tops.top_slots.iter().position(|&s| s == g)?;
        Some(self.tops.top_keys[i].2)
    }
    /// A top-level `let` known to hold `r`: each body reads its name so (R04.4.24).
    pub(super) fn keep_top_let(&mut self, var: VarRef, r: LetFact) {
        let VarRef::Global(g) = var else { return };
        if let Some(t) = self.top_binding(g) {
            self.sticky.top_lets.insert(t, r);
        }
    }
}

/// The salt a top-level domain's end slot is keyed under (`key_top_slot`).
const TOP_SLOT_SALT: u64 = 0x7059_510e;
const FRESH_SLOT_SALT: u64 = 0x6672_6573;

/// The key of fresh domain `c`'s `role` end (`$lo`, `$len`): the same in every body, so a body
/// reads the slot by key and a new fresh domain renumbers none (R02.9.4).
pub(super) fn fresh_key(c: &DomId, role: &str) -> cpl_ty::ty::TopValueId {
    cpl_ty::ty::TopValueId(cpl_base::ids::ItemNo::of_key(FRESH_SLOT_SALT, &(c, role)))
}
