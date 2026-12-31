//! A library's declarations made again from its answers (items.md A3 (d)): its items'
//! signatures, its modules' answers and its facts. What a reader finds a row by (the impl
//! lookups, the marks, each name's methods) is derived here as collecting derives it, never
//! written; a library that loads equals the one built from its source (`Decls: PartialEq`).
use std::collections::BTreeMap;
use std::sync::Arc;

use cpl_base::ids::{ItemId, Numbered};
use cpl_syntax::grammar::RoleMember;

use super::layer::Keyed;
use super::{
    Decls, FnId, ItemErrors, LibFacts, MarkIndex, ModuleAnswer, Signature, Syntax, NO_PROGRAM,
};
use crate::sym::Syms;
use crate::ty::Ty;

/// What a library's declarations are made from.
pub struct Answers<'a> {
    pub syntax: Syntax,
    /// Each item's signature, in item order.
    pub items: &'a [(ItemId, Arc<Signature>)],
    /// Each module's answer, by module.
    pub modules: &'a [ModuleAnswer],
    pub facts: &'a LibFacts,
}

/// Answers that don't make one library: a row no order names or an id its key doesn't give.
#[derive(Debug, PartialEq)]
pub struct BadAnswers(pub String);

/// Each row of one table, by its number, with the item that declares it.
type Rows<'a, T> = BTreeMap<u64, (&'a ItemId, &'a T)>;

fn table<I: Numbered, T: Clone>(
    what: &str,
    order: &[I],
    mut rows: Rows<'_, T>,
    places: &[String],
    salt: u64,
) -> Result<Keyed<I, T>, BadAnswers> {
    let mut k: Keyed<I, T> = Keyed::counted(salt);
    k.place(places);
    for &i in order {
        let Some((item, row)) = rows.remove(&i.no().0) else {
            return Err(BadAnswers(format!(
                "{what}: no item declares row {:?}",
                i.no()
            )));
        };
        if k.push(item, row.clone()).no() != i.no() {
            return Err(BadAnswers(format!("{what}: {item:?}'s key isn't its id")));
        }
    }
    match rows.is_empty() {
        true => Ok(k.frozen()),
        false => Err(BadAnswers(format!("{what}: rows no order names"))),
    }
}

impl Decls {
    pub fn rebuilt(a: Answers<'_>) -> Result<Decls, BadAnswers> {
        let mut d = Decls::of_answers(&a);
        d.take_tables(&a)?;
        d.take_signatures(a.items);
        d.sort_names();
        d.index_item_fns();
        d.find_role_members();
        d.name_top_doms();
        d.index_impls();
        if d.program != NO_PROGRAM {
            d.drop_unseen_impls();
        }
        d.rank_impls();
        d.marks_by = MarkIndex::of(&d);
        Ok(d)
    }

    /// Its modules' answers and the library's facts, before any row.
    fn of_answers(a: &Answers<'_>) -> Decls {
        let f = a.facts;
        let mut syms = Syms::default();
        for n in &f.names {
            syms.intern(n);
        }
        let core_types = Arc::new(super::tyconv::core_types(&mut syms));
        Decls {
            syntax: a.syntax.clone(),
            views: a.modules.iter().map(|m| m.view.clone()).collect(),
            ambiguous: (a.modules.iter())
                .map(|m| m.ambiguous.iter().copied().collect())
                .collect(),
            module_names: a.modules.iter().map(|m| m.name.clone()).collect(),
            of_std: f.of_std.clone(),
            within: a.modules.iter().map(|m| m.within).collect(),
            exports: a.modules.iter().map(|m| m.exports.clone()).collect(),
            program: (a.modules.iter().position(|m| m.program)).map_or(NO_PROGRAM, super::ModId),
            statements: (a.modules.iter().find(|m| m.program))
                .map_or_else(Vec::new, |m| m.statements.clone()),
            core: f.core,
            module_errors: a.modules.iter().map(|m| m.errors.clone()).collect(),
            refused: f.refused.clone(),
            tuples: Arc::new(f.tuples.iter().map(|(n, s)| (*n, *s)).collect()),
            member_types: Arc::new(f.member_types.iter().map(|(n, s)| (*n, *s)).collect()),
            sugar: f.sugar,
            roles: f.roles.clone(),
            records: Arc::new(f.records.iter().map(|(k, s)| (k.clone(), *s)).collect()),
            errors: f.errors.clone(),
            overloads: (a.modules.iter())
                .flat_map(|m| m.overloads.iter().cloned())
                .collect(),
            place_pairs: (a.modules.iter())
                .flat_map(|m| m.place_pairs.iter().copied())
                .collect(),
            top_doms: f.top_doms.iter().map(|(n, t)| (*n, t.clone())).collect(),
            top_types: f.top_types.clone(),
            fresh_doms: f.fresh_doms.clone(),
            dom_keys: f.dom_keys.clone(),
            dom_seen: f.dom_seen.iter().cloned().collect(),
            dom_rows_made: f.dom_rows_made,
            dom_random: f.dom_random.clone(),
            top_ranges: Arc::new(f.top_ranges.clone()),
            ranges_after: Arc::new(
                f.ranges_after
                    .iter()
                    .map(|(i, v)| (i.clone(), v.clone()))
                    .collect(),
            ),
            enum_rows: f.enum_rows.clone(),
            dom_made: f.dom_made.iter().map(|(i, n)| (i.clone(), *n)).collect(),
            top_values: Arc::new(f.top_values.clone()),
            operators: f.operators.clone(),
            operator_methods: f.operator_methods.iter().map(|(t, s)| (*t, *s)).collect(),
            literals: f.literals.clone(),
            memo_homes: f.memo_homes.iter().map(|(n, h)| (*n, *h)).collect(),
            seen: f.seen.clone(),
            unseen_records: f.unseen_records.iter().copied().collect(),
            core_types,
            syms,
            ..Decls::default()
        }
    }

    /// Each table's rows in the order the facts give, each id checked against its key.
    fn take_tables(&mut self, a: &Answers<'_>) -> Result<(), BadAnswers> {
        let order = &a.facts.order;
        let places = self.module_names.clone();
        macro_rules! keyed {
            ($field:ident, $what:literal) => {{
                let mut rows: Rows<'_, _> = BTreeMap::new();
                for (item, sig) in a.items {
                    for (id, row, ..) in &sig.$field {
                        if rows.insert(id.no().0, (item, row)).is_some() {
                            let e = format!("{}: two items declare row {:?}", $what, id.no());
                            return Err(BadAnswers(e));
                        }
                    }
                }
                self.$field = table($what, &order.$field, rows, &places, a.facts.salt)?;
            }};
        }
        keyed!(fns, "fns");
        keyed!(structs, "structs");
        keyed!(traits, "traits");
        keyed!(impls, "impls");
        keyed!(consts, "consts");
        keyed!(contexts, "contexts");
        keyed!(aliases, "aliases");
        Ok(())
    }

    /// Each item's facts and diagnostics into the tables that hold them, each fn's in row order.
    fn take_signatures(&mut self, sigs: &[(ItemId, Arc<Signature>)]) {
        let mut errors = ItemErrors::default();
        let mut by_row: Vec<(usize, FnId, &super::FnFacts)> = Vec::new();
        for (item, sig) in sigs {
            for (k, _, facts) in &sig.fns {
                by_row.push((self.fns.row_of(*k), *k, facts));
            }
            for (s, _, x) in &sig.structs {
                let sets = Arc::make_mut(&mut self.struct_sets);
                x.sets.map(|n| sets.insert(*s, n));
                if let Some(v) = &x.defaults {
                    Arc::make_mut(&mut self.struct_defaults).insert(*s, v.clone());
                }
                if let Some(v) = &x.arity {
                    Arc::make_mut(&mut self.struct_arity).insert(*s, v.clone());
                }
                if !x.errors.is_empty() {
                    errors.structs.insert(*s, x.errors.clone());
                }
            }
            for (t, _, x) in &sig.traits {
                self.absent.extend(x.absent.iter().cloned());
                if !x.errors.is_empty() {
                    errors.traits.insert(*t, x.errors.clone());
                }
            }
            self.misdeclared.extend(sig.misdeclared.iter().cloned());
            self.item_type_names
                .extend(with_item(item, &sig.type_names));
            self.use_names.extend(with_item(item, &sig.use_names));
            self.decorator_names
                .extend(with_item(item, &sig.decorator_names));
        }
        by_row.sort_by_key(|(r, ..)| *r);
        for (_, k, x) in by_row {
            let set = |on: bool, v: &mut Vec<FnId>| on.then(|| v.push(k));
            if x.rejected_body {
                self.rejected_bodies.insert(k);
            }
            if x.refused {
                self.refused_fns.insert(k);
            }
            if let Some(p) = &x.domain_params {
                self.domain_params.insert(k, p.clone());
            }
            if let Some(p) = &x.ordered_params {
                self.ordered_params.insert(k, p.clone());
            }
            set(x.coercion, &mut self.coercions);
            set(x.view, &mut self.view_fns);
            set(x.from_op, &mut self.from_op);
            self.op_fns.extend(x.ops.iter().map(|o| (*o, k)));
            set(x.pattern, &mut self.pattern_fns);
            set(x.input, &mut self.input_fns);
            if let Some(at) = &x.test {
                self.test_fns.push((k, at.clone()));
            }
            if let Some(at) = &x.interactor {
                self.interactor_fns.push((k, at.clone()));
            }
            set(x.index, &mut self.index_fns);
            if let Some(s) = &x.fresh_slots {
                self.fresh_slots.push((k, s.clone()));
            }
            set(x.ret_hole, &mut self.ret_holes);
            if let Some(c) = x.memo_clear {
                self.memo_clears.insert(k, c);
            }
            if let Some(ff) = x.free_form {
                self.free_forms.insert(k, ff);
            }
            if let Some(name) = x.method {
                self.methods.entry(name).or_default().push(k);
            }
            if !x.errors.is_empty() {
                errors.fns.insert(k, x.errors.clone());
            }
        }
        self.item_errors = errors;
    }

    /// Each item's fns, in the order it wrote them.
    fn index_item_fns(&mut self) {
        for k in self.fns.ids() {
            let item = self.fns.key(k).item.clone();
            self.item_fns.entry(item).or_default().push(k);
        }
        let fns = &self.fns;
        for v in self.item_fns.values_mut() {
            v.sort_by_key(|k| fns[*k].at);
        }
    }

    /// Each role trait's members, which check reaches by `RoleMember`, not by their text.
    pub(super) fn find_role_members(&mut self) {
        for m in RoleMember::ALL {
            let (role, name) = m.spelling();
            let role = super::Role::ALL.into_iter().find(|r| r.name() == role);
            let tr = role.and_then(|r| crate::views::RoleRows::role_trait(self, r));
            let found = (tr.zip(self.syms.get(name)))
                .and_then(|(tr, s)| self.traits[tr].methods.get(&s).map(|f| (s, *f)));
            if let Some(found) = found {
                self.role_members.insert(m, found);
            }
        }
    }

    /// Each top-level domain's name: the least of the names it has.
    pub(super) fn name_top_doms(&mut self) {
        for (&n, t) in &self.top_doms {
            if let Ty::Dom(i) = t {
                let at = self.top_dom_names.entry(i.clone()).or_insert(n);
                if self.syms.text(n) < self.syms.text(*at) {
                    *at = n;
                }
            }
        }
    }
}

fn with_item<'a, T: Clone>(
    item: &'a ItemId,
    v: &'a [(super::ModId, T)],
) -> impl Iterator<Item = (super::ModId, ItemId, T)> + 'a {
    v.iter().map(move |(m, x)| (*m, item.clone(), x.clone()))
}
