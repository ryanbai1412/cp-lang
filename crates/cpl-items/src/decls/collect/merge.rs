//! Std's declarations made apart, one group of modules at a time, and joined: each id keeps the
//! number its group gave it, and every order is by place (decision 735), so the join is the same
//! whatever groups were made and in what order they are given.
use super::*;
use crate::modules::{StdComponent, StdReads};
use std::hash::Hash;
use std::sync::Arc;

/// What making std's declarations reads (db.md `items::Cx`): its groups, each module's read, the id salt, and each
/// group's declarations made alone. The driver answers it; decls never sees the query database.
pub trait Cx {
    type Error;
    fn components(&self) -> Result<Arc<[StdComponent]>, Self::Error>;
    fn reads(&self) -> Result<StdReads, Self::Error>;
    fn salt(&self) -> Result<u64, Self::Error>;
    fn group(&self, c: usize) -> Result<Arc<Prepared>, Self::Error>;
}

/// The rows of `parts`, each once, in the first part's order that has it.
fn union<T: PartialEq + Clone>(parts: &[&[T]]) -> Vec<T> {
    let mut out: Vec<T> = Vec::new();
    for p in parts {
        for t in p.iter() {
            if !out.contains(t) {
                out.push(t.clone());
            }
        }
    }
    out
}

fn union_hashed<T: Eq + Hash + Clone>(parts: &[&[T]]) -> Vec<T> {
    let mut seen = HashSet::new();
    (parts.iter().flat_map(|p| p.iter()))
        .filter(|t| seen.insert((*t).clone()))
        .cloned()
        .collect()
}

fn joined<K: Eq + Hash + Clone, V: Clone>(parts: &[&HashMap<K, V>]) -> HashMap<K, V> {
    let mut out = HashMap::new();
    for p in parts {
        for (k, v) in p.iter() {
            out.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
    out
}

/// Each part's tuple and member claims, the first part's of each arity and member name holding.
fn merged_claims(ds: &[&Decls]) -> crate::sig::StructClaims {
    let mut out = crate::sig::StructClaims::default();
    for d in ds {
        for (n, s) in &d.claims.tuples {
            out.add(*s, crate::sig::Claim::Tuple(*n));
        }
        for (m, s) in &d.claims.members {
            if out.member(*m).is_none() {
                out.add(*s, crate::sig::Claim::Member(*m));
            }
        }
    }
    out
}

/// Each name's first entry among `parts`, as `joined` keeps a map's, in the parts' order.
fn first_named<'a, K: PartialEq + Clone + 'a, I: Clone + 'a, T: Clone + 'a>(
    parts: impl Iterator<Item = &'a [(K, I, T)]>,
) -> Vec<(K, I, T)> {
    let mut out: Vec<(K, I, T)> = Vec::new();
    for p in parts.flatten() {
        if !out.iter().any(|o| o.0 == p.0) {
            out.push(p.clone());
        }
    }
    out
}

fn first<T: Copy>(parts: &[Option<T>]) -> Option<T> {
    parts.iter().flatten().next().copied()
}

/// Group `c` of `std_components`, made alone (`std_group(c)`): its modules built over the merge
/// of every group it reads, deriving the `@derive`s declared in the modules it reads.
pub fn prepare_group<I: Cx>(i: &I, c: usize) -> Result<Prepared, I::Error> {
    let groups = i.components()?;
    let (mods, reads, records) = i.reads()?;
    let std = StdStart {
        reads: &reads,
        records: &records,
        salt: i.salt()?,
    };
    let under = under(&groups, c);
    let base = match under.is_empty() {
        true => None,
        false => Some(merged(i, &groups, &under)?),
    };
    let mut building = vec![false; mods.len()];
    for &m in &groups[c].modules {
        building[m] = true;
    }
    let mut seen = building.clone();
    for &m in under.iter().flat_map(|&i| &groups[i].modules) {
        seen[m] = true;
    }
    let kind = Kind::Std(Derives::Seen(&seen));
    let empty = HashMap::new();
    Ok(layer(
        base.as_ref(),
        Some(&std),
        &mods,
        &building,
        &[],
        &empty,
        kind,
    )
    .0)
}

/// Std's declarations (`std_decls`): every group's, merged in `StdModules` place, then what no
/// group could make alone (std_derived, contract 02 "Std groups"), building no module again.
pub fn prepare_by_groups<I: Cx>(i: &I) -> Result<Prepared, I::Error> {
    let groups = i.components()?;
    let (mods, reads, records) = i.reads()?;
    let std = StdStart {
        reads: &reads,
        records: &records,
        salt: i.salt()?,
    };
    let whole = merged(i, &groups, &(0..groups.len()).collect::<Vec<_>>())?;
    let none = vec![false; mods.len()];
    let empty = HashMap::new();
    let kind = Kind::Std(Derives::Rest);
    let (mut std, _) = layer(Some(&whole), Some(&std), &mods, &none, &[], &empty, kind);
    std.d = std::mem::take(&mut std.d).by_place_frozen();
    std.own = std::mem::take(&mut std.own).frozen();
    std.public = std::mem::take(&mut std.public).frozen();
    Ok(std)
}

/// The groups group `c` reads, its imports' too, by place.
pub fn under(groups: &[StdComponent], c: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut todo = groups[c].imports.clone();
    while let Some(i) = todo.pop() {
        if !out.contains(&i) {
            out.push(i);
            todo.extend(&groups[i].imports);
        }
    }
    out.sort_unstable();
    out
}

/// The groups `which` made apart (`std_group`), joined: each module's rows are its group's.
fn merged<I: Cx>(i: &I, groups: &[StdComponent], which: &[usize]) -> Result<Prepared, I::Error> {
    let made = (which.iter())
        .map(|&c| i.group(c))
        .collect::<Result<Vec<_>, _>>()?;
    let ps = made.iter().map(|p| &**p).collect::<Vec<_>>();
    let built = (which.iter())
        .map(|&c| &groups[c].modules[..])
        .collect::<Vec<_>>();
    let n = ps.iter().map(|p| p.d.module_names.len()).max().unwrap_or(0);
    // Which part built each module: its rows are that part's.
    let mut owner = vec![0; n];
    for (i, built) in built.iter().enumerate() {
        for &m in built.iter() {
            owner[m] = i;
        }
    }
    let per_module = |m: usize| ps[owner[m]];
    let ds = ps.iter().map(|p| &p.d).collect::<Vec<_>>();
    let d = Decls::merged(&ds, &owner);
    let mut shapes = union(&ps.iter().map(|p| &p.shapes[..]).collect::<Vec<_>>());
    shapes.sort();
    let mut rows = union(&ps.iter().map(|p| &p.rows[..]).collect::<Vec<_>>());
    rows.sort();
    let mut forms = union(&ps.iter().map(|p| &p.forms[..]).collect::<Vec<_>>());
    forms.sort();
    let mut writers: HashMap<Vec<String>, Vec<ModId>> = HashMap::new();
    for p in &ps {
        for (s, by) in &p.writers {
            let w = writers.entry(s.clone()).or_default();
            w.extend(
                by.iter()
                    .filter(|m| !w.contains(m))
                    .copied()
                    .collect::<Vec<_>>(),
            );
            w.sort_by_key(|m| m.0);
        }
    }
    let read = (0..n)
        .map(|m| per_module(m).read.get(m).cloned().unwrap_or_default())
        .collect();
    let rules = (0..n)
        .map(|m| per_module(m).rules.get(m).cloned().unwrap_or_default())
        .collect();
    Ok(Prepared {
        read: Arc::new(read),
        rules: Arc::new(rules),
        d,
        own: (0..n).map(|m| per_module(m).own[m].clone()).collect(),
        public: (0..n).map(|m| per_module(m).public[m].clone()).collect(),
        shapes,
        rows,
        forms,
        writers,
        variadics: (ps.iter().map(|p| &p.variadics))
            .max_by_key(|v| v.len())
            .cloned()
            .unwrap_or_default(),
        core_first: ps.iter().find_map(|p| p.core_first.clone()),
        core_uses: (ps.iter().map(|p| &p.core_uses))
            .max_by_key(|u| u.len())
            .cloned()
            .unwrap_or_default(),
        records: (ps.iter().map(|p| &p.records))
            .max_by_key(|r| r.len())
            .cloned()
            .unwrap_or_default(),
    })
}

impl Decls {
    /// Its tables in place order, frozen, and its lookups indexed in that order: std's
    /// declarations as programs read them, and as its answers rebuild them.
    pub(super) fn by_place_frozen(self) -> Decls {
        let mut d = Decls {
            fns: self.fns.by_place().frozen(),
            structs: self.structs.by_place().frozen(),
            traits: self.traits.by_place().frozen(),
            impls: self.impls.by_place().frozen(),
            views: self.views.frozen(),
            consts: self.consts.by_place().frozen(),
            contexts: self.contexts.by_place().frozen(),
            aliases: self.aliases.by_place().frozen(),
            ..self
        };
        d.sort_names();
        (d.impls_by_trait, d.impls_by_member, d.impls_by_head) = Default::default();
        (d.impls_unheaded, d.impls_by_trait_head) = Default::default();
        d.index_impls();
        d.rank_impls();
        d.marks_by = MarkIndex::of(&d);
        d
    }

    fn plain<T: PartialEq + Clone>(ds: &[&Decls], get: impl Fn(&Decls) -> &Vec<T>) -> Vec<T> {
        union(&ds.iter().map(|d| &get(d)[..]).collect::<Vec<_>>())
    }

    /// The fns any of `ds` holds in the set `get` reads.
    fn fn_set<S>(ds: &[&Decls], get: impl Fn(&Decls) -> &S) -> S
    where
        S: FromIterator<FnId>,
        for<'s> &'s S: IntoIterator<Item = &'s FnId>,
    {
        ds.iter()
            .flat_map(|d| get(d).into_iter().copied())
            .collect()
    }

    fn merged_sugar(ds: &[&Decls]) -> Sugar {
        let f = |g: &dyn Fn(&Sugar) -> Option<StructId>| {
            first(&ds.iter().map(|d| g(&d.sugar)).collect::<Vec<_>>())
        };
        let h = |g: &dyn Fn(&Sugar) -> Option<FnId>| {
            first(&ds.iter().map(|d| g(&d.sugar)).collect::<Vec<_>>())
        };
        Sugar {
            list: f(&|s| s.list),
            str: f(&|s| s.str),
            map: f(&|s| s.map),
            array: f(&|s| s.array),
            str_literal: h(&|s| s.str_literal),
            range_literal: h(&|s| s.range_literal),
            bounds_literal: h(&|s| s.bounds_literal),
        }
    }

    fn merged_roles(ds: &[&Decls]) -> Roles {
        let s = |g: &dyn Fn(&Roles) -> Option<StructId>| {
            first(&ds.iter().map(|d| g(&d.roles)).collect::<Vec<_>>())
        };
        let f = |g: &dyn Fn(&Roles) -> Option<FnId>| {
            first(&ds.iter().map(|d| g(&d.roles)).collect::<Vec<_>>())
        };
        let t = |g: &dyn Fn(&Roles) -> Option<TraitId>| {
            first(&ds.iter().map(|d| g(&d.roles)).collect::<Vec<_>>())
        };
        let mut trace = union_hashed(&ds.iter().map(|d| &d.roles.trace[..]).collect::<Vec<_>>());
        trace.sort_by_key(|f| {
            ds.iter()
                .find_map(|d| d.fns.ids().position(|g| g == *f))
                .unwrap_or(0)
        });
        Roles {
            option: s(&|r| r.option),
            print: f(&|r| r.print),
            write: f(&|r| r.write),
            trace,
            iteration: t(&|r| r.iteration),
            recipe: s(&|r| r.recipe),
            comprehension: s(&|r| r.comprehension),
            entry: s(&|r| r.entry),
            cut: s(&|r| r.cut),
            domain: t(&|r| r.domain),
            order: t(&|r| r.order),
            convert: t(&|r| r.convert),
            batch_source: t(&|r| r.batch_source),
            reads_as: t(&|r| r.reads_as),
            from_int: t(&|r| r.from_int),
            counted: t(&|r| r.counted),
            bounds: t(&|r| r.bounds),
            endpoint: t(&|r| r.endpoint),
            interpolate: f(&|r| r.interpolate),
            pack: s(&|r| r.pack),
            interactor: s(&|r| r.interactor),
            derive_fields: t(&|r| r.derive_fields),
            derive_parts: t(&|r| r.derive_parts),
            derive_named: t(&|r| r.derive_named),
            variant_check: f(&|r| r.variant_check),
            variant_tag: f(&|r| r.variant_tag),
            token_input: f(&|r| r.token_input),
            collect: f(&|r| r.collect),
            walk_equal: f(&|r| r.walk_equal),
            write_slice: f(&|r| r.write_slice),
            row_views: f(&|r| r.row_views),
            column_views: f(&|r| r.column_views),
            project_row: f(&|r| r.project_row),
            project_column: f(&|r| r.project_column),
            todo: f(&|r| r.todo),
            debug: f(&|r| r.debug),
            debug_all: f(&|r| r.debug_all),
            alphabet: f(&|r| r.alphabet),
            fail: f(&|r| r.fail),
            key_prefix: f(&|r| r.key_prefix),
            key_suffix: f(&|r| r.key_suffix),
            skip_prefix: f(&|r| r.skip_prefix),
            skip_suffix: f(&|r| r.skip_suffix),
            fields: f(&|r| r.fields),
            memo_table: t(&|r| r.memo_table),
            random: t(&|r| r.random),
            uniform: t(&|r| r.uniform),
            lawful: t(&|r| r.lawful),
            views: t(&|r| r.views),
            indexed: t(&|r| r.indexed),
            plain: t(&|r| r.plain),
            clone: t(&|r| r.clone),
            finite: t(&|r| r.finite),
        }
    }

    /// `parts`' declarations joined, each module's from `owner[module]`'s part.
    fn merged(ds: &[&Decls], owner: &[usize]) -> Decls {
        let n = owner.len();
        let fns = Keyed::merged(&ds.iter().map(|d| &d.fns).collect::<Vec<_>>());
        let structs = Keyed::merged(&ds.iter().map(|d| &d.structs).collect::<Vec<_>>());
        let traits = Keyed::merged(&ds.iter().map(|d| &d.traits).collect::<Vec<_>>());
        let impls = Keyed::merged(&ds.iter().map(|d| &d.impls).collect::<Vec<_>>());
        let consts = Keyed::merged(&ds.iter().map(|d| &d.consts).collect::<Vec<_>>());
        let contexts = Keyed::merged(&ds.iter().map(|d| &d.contexts).collect::<Vec<_>>());
        let aliases = Keyed::merged(&ds.iter().map(|d| &d.aliases).collect::<Vec<_>>());
        let fn_row = |f: &FnId| fns.row_of(*f);
        let by_fn = |mut v: Vec<FnId>| {
            v.sort_by_key(fn_row);
            v
        };
        let fn_lists = |get: &dyn Fn(&Decls) -> &Vec<FnId>| {
            by_fn(union_hashed(
                &ds.iter().map(|d| &get(d)[..]).collect::<Vec<_>>(),
            ))
        };
        let pair_lists = |get: &dyn Fn(&Decls) -> &Vec<(FnId, SourceId)>| {
            let mut v = union(&ds.iter().map(|d| &get(d)[..]).collect::<Vec<_>>());
            v.sort_by_key(|(f, _)| fns.row_of(*f));
            v
        };
        let maps = |get: &dyn Fn(&Decls) -> &HashMap<FnId, Vec<usize>>| {
            joined(&ds.iter().map(|d| get(d)).collect::<Vec<_>>())
        };
        let module = |m: usize| ds[owner[m]];
        let mut item_fns: HashMap<ItemId, Vec<FnId>> = HashMap::new();
        for d in ds {
            for (item, fs) in &d.item_fns {
                item_fns.entry(item.clone()).or_default().extend(fs);
            }
        }
        for v in item_fns.values_mut() {
            v.sort_by_key(fn_row);
            v.dedup();
        }
        let mut methods: HashMap<Sym, Vec<FnId>> = HashMap::new();
        for d in ds {
            for (s, fs) in &d.methods {
                methods.entry(*s).or_default().extend(fs);
            }
        }
        for v in methods.values_mut() {
            v.sort_by_key(fn_row);
            v.dedup();
        }
        let mut overloads: HashMap<FnId, Vec<FnId>> = HashMap::new();
        for d in ds {
            for (f, fs) in &d.overloads {
                overloads.entry(*f).or_default().extend(fs);
            }
        }
        for v in overloads.values_mut() {
            v.sort_by_key(fn_row);
            v.dedup();
        }
        let mut dom_made: HashMap<ItemId, u32> = HashMap::new();
        for d in ds {
            for (item, &k) in &d.dom_made {
                let had = dom_made.entry(item.clone()).or_default();
                *had = (*had).max(k);
            }
        }
        let mut syms = Syms::default();
        for d in ds {
            syms.join(&d.syms);
        }
        let mut item_errors = ItemErrors::default();
        for d in ds {
            item_errors
                .fns
                .extend(d.item_errors.fns.iter().map(|(k, v)| (*k, v.clone())));
            item_errors
                .structs
                .extend(d.item_errors.structs.iter().map(|(k, v)| (*k, v.clone())));
            item_errors
                .traits
                .extend(d.item_errors.traits.iter().map(|(k, v)| (*k, v.clone())));
        }
        // Each part made every row of its domains but perhaps not their random ones.
        let dom_keys = Decls::plain(ds, |d| &d.dom_keys);
        let dom_random = union_hashed(&ds.iter().map(|d| &d.dom_random[..]).collect::<Vec<_>>());
        let mut enum_rows = union_hashed(&ds.iter().map(|d| &d.enum_rows[..]).collect::<Vec<_>>());
        enum_rows.sort_by_key(|s| structs.row_of(*s));
        let mut op_fns = union(&ds.iter().map(|d| &d.op_fns[..]).collect::<Vec<_>>());
        op_fns.sort_by_key(|(_, f)| fns.row_of(*f));
        let mut fresh_slots = union(&ds.iter().map(|d| &d.fresh_slots[..]).collect::<Vec<_>>());
        fresh_slots.sort_by_key(|(f, _)| fns.row_of(*f));
        let arcs = |get: &dyn Fn(&Decls) -> Option<&Arc<Vec<TopValue>>>| {
            Arc::new(union(
                &ds.iter()
                    .filter_map(|d| get(d).map(|a| &a[..]))
                    .collect::<Vec<_>>(),
            ))
        };
        let ret_holes = fn_lists(&|d| &d.ret_holes);
        let coercions = fn_lists(&|d| &d.coercions);
        let view_fns = fn_lists(&|d| &d.view_fns);
        let from_op = fn_lists(&|d| &d.from_op);
        let pattern_fns = fn_lists(&|d| &d.pattern_fns);
        let input_fns = fn_lists(&|d| &d.input_fns);
        let index_fns = fn_lists(&|d| &d.index_fns);
        let mut d = Decls {
            test_fns: pair_lists(&|d| &d.test_fns),
            interactor_fns: pair_lists(&|d| &d.interactor_fns),
            checker_fns: pair_lists(&|d| &d.checker_fns),
            syntax: crate::decls::Syntax::merged(ds.iter().map(|d| &d.syntax)),
            fns,
            item_fns,
            structs,
            traits,
            impls,
            views: (0..n)
                .map(|m| {
                    let v = &module(m).views;
                    if m < v.len() {
                        v[m].clone()
                    } else {
                        Arc::default()
                    }
                })
                .collect(),
            ambiguous: (0..n)
                .map(|m| module(m).ambiguous.get(m).cloned().unwrap_or_default())
                .collect(),
            module_names: module(0).module_names.clone(),
            of_std: vec![true; n],
            within: (0..n)
                .map(|m| module(m).within.get(m).copied().flatten())
                .collect(),
            exports: (0..n)
                .map(|m| module(m).exports.get(m).cloned().unwrap_or_default())
                .collect(),
            program: NO_PROGRAM,
            core: first(&ds.iter().map(|d| d.core).collect::<Vec<_>>()),
            statements: Vec::new(),
            module_errors: (0..n)
                .map(|m| module(m).module_errors.get(m).cloned().unwrap_or_default())
                .collect(),
            item_errors,
            refused: Decls::plain(ds, |d| &d.refused),
            consts,
            contexts,
            struct_sets: Arc::new(joined(
                &ds.iter().map(|d| &*d.struct_sets).collect::<Vec<_>>(),
            )),
            struct_defaults: Arc::new(joined(
                &ds.iter().map(|d| &*d.struct_defaults).collect::<Vec<_>>(),
            )),
            struct_arity: Arc::new(joined(
                &ds.iter().map(|d| &*d.struct_arity).collect::<Vec<_>>(),
            )),
            claims: Arc::new(merged_claims(ds)),
            sugar: Decls::merged_sugar(ds),
            roles: Decls::merged_roles(ds),
            record_home: ds.iter().find_map(|d| d.record_home.clone()),
            aliases,
            errors: Decls::plain(ds, |d| &d.errors),
            misdeclared: Decls::plain(ds, |d| &d.misdeclared),
            item_type_names: Decls::plain(ds, |d| &d.item_type_names),
            use_names: Decls::plain(ds, |d| &d.use_names),
            decorator_names: Decls::plain(ds, |d| &d.decorator_names),
            absent: Decls::plain(ds, |d| &d.absent),
            rejected_bodies: Decls::fn_set(ds, |d| &d.rejected_bodies),
            refused_fns: Decls::fn_set(ds, |d| &d.refused_fns),
            methods,
            overloads,
            place_pairs: (ds.iter())
                .flat_map(|d| d.place_pairs.iter().map(|(a, b)| (*a, *b)))
                .collect(),
            top_doms: joined(&ds.iter().map(|d| &d.top_doms).collect::<Vec<_>>()),
            top_types: first_named(ds.iter().map(|d| &d.top_types[..])),
            fresh_doms: Decls::plain(ds, |d| &d.fresh_doms),
            dom_rows_made: dom_keys.len(),
            dom_keys,
            dom_random,
            top_ranges: Arc::new(union(
                &ds.iter().map(|d| &d.top_ranges[..]).collect::<Vec<_>>(),
            )),
            ranges_after: Arc::new(joined(
                &ds.iter().map(|d| &*d.ranges_after).collect::<Vec<_>>(),
            )),
            enum_rows,
            fresh_slots,
            ret_holes,
            top_values: arcs(&|d| Some(&d.top_values)),
            operators: Decls::plain(ds, |d| &d.operators),
            operator_methods: joined(&ds.iter().map(|d| &d.operator_methods).collect::<Vec<_>>()),
            literals: Decls::plain(ds, |d| &d.literals),
            domain_params: maps(&|d| &d.domain_params),
            ordered_params: maps(&|d| &d.ordered_params),
            coercions,
            view_fns,
            memo_homes: joined(&ds.iter().map(|d| &d.memo_homes).collect::<Vec<_>>()),
            role_members: joined(&ds.iter().map(|d| &d.role_members).collect::<Vec<_>>()),
            memo_clears: joined(&ds.iter().map(|d| &d.memo_clears).collect::<Vec<_>>()),
            from_op,
            op_fns,
            pattern_fns,
            input_fns,
            index_fns,
            marks_by: MarkIndex::default(),
            top_dom_names: joined(&ds.iter().map(|d| &d.top_dom_names).collect::<Vec<_>>()),
            free_forms: joined(&ds.iter().map(|d| &d.free_forms).collect::<Vec<_>>()),
            seen: vec![true; n],
            unseen_records: ds
                .iter()
                .flat_map(|d| d.unseen_records.iter().copied())
                .collect(),
            impls_by_trait: HashMap::new(),
            impls_by_member: HashMap::new(),
            impls_by_head: HashMap::new(),
            impls_unheaded: Vec::new(),
            impls_by_trait_head: Default::default(),
            syms,
            core_types: (ds.iter().map(|d| &d.core_types))
                .find(|c| !c.is_empty())
                .cloned()
                .unwrap_or_default(),
            impls_ranked: None,
            dom_seen: ds.iter().flat_map(|d| d.dom_seen.iter().cloned()).collect(),
            dom_made,
        };
        d.index_impls();
        d.rank_impls();
        d.marks_by = MarkIndex::of(&d);
        d
    }

    /// The impl lookups, from the impls in their order.
    pub(in crate::decls) fn index_impls(&mut self) {
        for (k, im) in self.impls.ids().zip(self.impls.iter()) {
            self.impls_by_trait.entry(im.trait_.tr).or_default().push(k);
            let head = match im.for_ {
                Ty::Struct(s, ..) => {
                    self.impls_by_head.entry(s).or_default().push(im.trait_.tr);
                    Some(s)
                }
                _ => {
                    self.impls_unheaded.push(im.trait_.tr);
                    None
                }
            };
            (self
                .impls_by_trait_head
                .entry((im.trait_.tr, head))
                .or_default())
            .push(k);
            let mut names: Vec<Sym> = im.methods.keys().copied().collect();
            names.extend(self.traits[im.trait_.tr].methods.keys());
            let mut seen = HashSet::new();
            names.retain(|n| seen.insert(*n));
            for n in names {
                self.impls_by_member.entry(n).or_default().push(k);
            }
        }
    }
}
