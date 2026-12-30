//! The top level's state while its body is checked: its globals, slots and ranges.

use super::*;

/// The top level's values, slots and ranges: part of its `Answer` (5.1a).
pub(super) struct Tops {
    /// Each top-level value's item and name, in `top_values` order: the global a `let` fills.
    pub(super) top_keys: Vec<(ItemId, Sym, cpl_ty::ty::TopValueId, Option<next::Type>)>,
    /// A top-level domain a top-level statement named before the line declaring it.
    pub(super) early: Option<DomId>,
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
}

impl Tops {
    pub(super) fn new(
        top_values: &[cpl_items::decls::TopValue],
        keyed: &dyn Keyed,
        syms: &dyn cpl_items::sym::SymLookup,
    ) -> Tops {
        Tops {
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
    /// A top-level `let` known to hold `r`: each body reads its name so (R04.4.24).
    pub(super) fn keep_top_let(&mut self, var: VarRef, r: (i64, i64)) {
        let VarRef::Global(g) = var else { return };
        let t = self.tops.top_slots.iter().position(|&s| s == g);
        if let Some(t) = t.map(|i| self.tops.top_keys[i].2) {
            self.sticky.top_lets.insert(t, r);
        }
    }
}
