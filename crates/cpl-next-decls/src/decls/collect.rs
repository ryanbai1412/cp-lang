//! Collecting declarations: std's once, and each program's as a layer over them.
use super::forms::{Form, ImplForm, Reader, TyForm, UseForm};
use super::impls::{supertraits_unmet, Impls};
use super::inherent::inherent_impl;
use super::read::ModuleRead;
use super::trait_impl::Asks;
use super::*;
use crate::attrs::Decorator;
use crate::synth::{enum_structs, module_derived};
use cpl_next_ir::ids::{ItemId, SourceId};
use cpl_next_ir::unbuilt::Unbuilt;
use cpl_next_syntax::ast::AstNode as _;
use cpl_next_syntax::grammar::RoleMember;

mod merge;
pub(crate) use merge::{prepare_by_groups, prepare_group};

/// What each module declares, by name, and which of those names it exports.
type OwnNames = Layer<HashMap<String, Named>>;
type PublicNames = Layer<HashSet<String>>;

/// Std's declarations, collected once and never written after: the core's and every std
/// module's. A program's declarations are a layer over them.
pub struct Prepared {
    /// Each std module's forms, which a program's layer reads its derives and roles from too.
    pub read: Arc<Vec<Vec<(ItemId, Form)>>>,
    pub(crate) d: Decls,
    own: OwnNames,
    public: PublicNames,
    /// The record shapes std writes, sorted.
    shapes: Vec<Vec<String>>,
    /// The row bounds std writes, sorted: each is a core trait (R08.4.1).
    rows: Vec<Vec<String>>,
    /// The `without` forms std writes, sorted: each is a core trait too.
    forms: Vec<crate::records::Form>,
    /// The core's generated record forms: a struct, row trait and `without` trait per shape.
    records: Vec<(ItemId, Form)>,
    /// Each record shape std writes and the modules that write it.
    writers: HashMap<Vec<String>, Vec<ModId>>,
}

/// Std's declarations: `mods` are the core and std's modules.
pub fn prepare(mods: &[crate::modules::Module]) -> Prepared {
    prepare_read(mods, &reads(mods), &records(mods))
}

/// Std's declarations from `mods`, each one's `reads` and the records each one writes, the
/// same modules read alone.
pub fn prepare_read(
    mods: &[crate::modules::Module],
    reads: &[Arc<ModuleRead>],
    records: &[Arc<crate::records::Written>],
) -> Prepared {
    prepare_std(mods, reads, records, false)
}

fn records(mods: &[crate::modules::Module]) -> Vec<Arc<crate::records::Written>> {
    let variadics = crate::records::variadics(mods);
    (mods.iter())
        .map(|m| Arc::new(crate::records::written(std::slice::from_ref(m), &variadics)))
        .collect()
}

fn reads(mods: &[crate::modules::Module]) -> Vec<Arc<ModuleRead>> {
    mods.iter()
        .map(|m| Arc::new(super::read::read_module(m)))
        .collect()
}

/// Std's declarations as [`prepare`] makes them, but with every fn, struct, trait, const and
/// context number counted from the other end, its module's place and its place in it alike: a
/// test that ids' numbers order nothing (contracts/02-declarations.md, "Ids").
pub fn prepare_renumbered(mods: &[crate::modules::Module]) -> Prepared {
    prepare_std(mods, &reads(mods), &records(mods), true)
}

fn prepare_std(
    mods: &[crate::modules::Module],
    reads: &[Arc<ModuleRead>],
    records: &[Arc<crate::records::Written>],
    reversed: bool,
) -> Prepared {
    let std = StdStart {
        reads,
        records,
        reversed,
    };
    let all = vec![true; mods.len()];
    let (mut std, _) = layer(
        None,
        Some(&std),
        mods,
        &all,
        &[],
        &HashMap::new(),
        Kind::Std(Derives::Every),
    );
    std.d = std::mem::take(&mut std.d).by_place_frozen();
    std.own = std::mem::take(&mut std.own).frozen();
    std.public = std::mem::take(&mut std.public).frozen();
    std
}

/// A program's declarations over std's: `mods` are std's modules in their order, then the
/// program's libraries and the program; `seen` says which of them the program loads.
pub fn collect(
    std: &Prepared,
    mods: &[crate::modules::Module],
    seen: &[bool],
    prelude: &HashMap<String, String>,
) -> Decls {
    let after_std: Vec<bool> = (0..mods.len())
        .map(|mi| mi >= std.d.module_names.len())
        .collect();
    let (layer, main) = layer(
        Some(std),
        None,
        mods,
        &after_std,
        seen,
        prelude,
        Kind::Program,
    );
    let mut d = layer.d;
    d.statements = main;
    d
}

/// What std's own layer starts from: each module read alone, and whether its ids count down.
struct StdStart<'a> {
    reads: &'a [Arc<ModuleRead>],
    records: &'a [Arc<crate::records::Written>],
    reversed: bool,
}

/// What a layer builds: the program over std, or std's modules, with the derives it makes.
#[derive(Clone, Copy)]
enum Kind<'a> {
    Program,
    Std(Derives<'a>),
}

/// Which `@derive` traits a layer derives for its structs (contract 02): every one for a program
/// or std made whole; in a std group, those declared in a module the group reads; and in
/// `std_derived`, over every group's declarations, each one a std struct lacks: those its group
/// could not see, and those whose fields' impls only `std_derived` makes.
#[derive(Clone, Copy)]
pub(crate) enum Derives<'a> {
    Every,
    Seen(&'a [bool]),
    Rest,
}

impl Derives<'_> {
    fn keeps(self, home: ModId) -> bool {
        match self {
            Derives::Every | Derives::Rest => true,
            Derives::Seen(seen) => seen[home.0],
        }
    }
}

impl Decls {
    /// Whether the struct `name` of module `mi` has an impl of the trait derived impl `imp` is of.
    fn has_derived(&self, own: &OwnNames, mi: usize, name: &str, imp: &ImplForm) -> bool {
        let (Some(TyForm::Named(tr, _)), Some(home)) = (&imp.trait_, imp.trait_home) else {
            return false;
        };
        let Some(Named::Trait(t)) = self.views[home.0].get(tr).copied() else {
            return false;
        };
        let Some(Named::Struct(s)) = own[mi].get(name).copied() else {
            return false;
        };
        (self.impls_by_trait.get(&t).into_iter().flatten())
            .any(|&k| matches!(&self.impls[k].for_, cpl_next_ir::ty::Ty::Struct(x, ..) if *x == s))
    }
}

/// A layer of declarations: a program's over std's prepared `base`, or `std`'s own. It builds
/// the modules `building` marks; the others' declarations are the base's. `is_program` says the last
/// module is a program's: a std layer over a std base sets it false.
fn layer(
    base: Option<&Prepared>,
    std: Option<&StdStart>,
    mods: &[crate::modules::Module],
    building: &[bool],
    seen: &[bool],
    prelude: &HashMap<String, String>,
    kind: Kind,
) -> (Prepared, Vec<ItemId>) {
    let (is_program, derives) = match kind {
        Kind::Program => (true, Derives::Every),
        Kind::Std(derives) => (false, derives),
    };
    let reversed = std.is_some_and(|s| s.reversed);
    let built: Vec<crate::modules::Module> = (mods.iter().zip(building))
        .filter(|(_, b)| **b)
        .map(|(m, _)| m.clone())
        .collect();
    let mut d = match base {
        Some(b) => b.d.clone(),
        None => Decls {
            fns: Keyed::counted(reversed),
            structs: Keyed::counted(reversed),
            traits: Keyed::counted(reversed),
            consts: Keyed::counted(reversed),
            contexts: Keyed::counted(reversed),
            impls: Keyed::counted(reversed),
            aliases: Keyed::counted(reversed),
            ..Decls::default()
        },
    };
    if base.is_none() {
        // Renumbered, std's names are interned in another order first: ids order nothing.
        for r in (std.iter())
            .filter(|s| s.reversed)
            .flat_map(|s| s.reads.iter().rev())
        {
            r.join_names(&mut d.syms);
        }
        d.core_types = Arc::new(super::tyconv::core_types(&mut d.syms));
    }
    d.impls_ranked = None;
    let (fns_from, impls_from, aliases_from) = (d.fns.len(), d.impls.len(), d.aliases.len());
    let n = mods.len();
    d.program = ModId(match is_program {
        true => n - 1,
        false => usize::MAX,
    });
    d.module_names = mods.iter().map(|m| m.name.clone()).collect();
    // Each module's keys are numbered under its place, so its ids are the same whatever the
    // modules before it declare (contracts/02-declarations.md, "Ids").
    let m = &d.module_names;
    d.fns.place(m);
    d.structs.place(m);
    d.traits.place(m);
    d.consts.place(m);
    d.contexts.place(m);
    d.impls.place(m);
    d.aliases.place(m);
    if base.is_none() {
        d.core = (mods.iter())
            .position(|m| crate::modules::module_role(&m.items) == Some(Role::Core))
            .map(ModId);
    }
    let core = d.core;
    d.of_std = match base {
        None => vec![true; n],
        Some(b) => {
            let std: HashSet<&str> = (b.d.module_names.iter().zip(&b.d.of_std))
                .filter_map(|(m, &s)| s.then_some(m.as_str()))
                .collect();
            mods.iter().map(|m| std.contains(m.name.as_str())).collect()
        }
    };
    d.within = (mods.iter())
        .map(|m| {
            let w = m.within.as_ref()?;
            mods.iter().position(|x| x.name == *w).map(ModId)
        })
        .collect();
    let within = d.within.clone();
    let in_program: Vec<bool> = (0..n).map(|i| d.of_program(ModId(i))).collect();
    d.module_errors.resize(n, Vec::new());
    d.seen = match is_program {
        true => seen.to_vec(),
        false => vec![true; n],
    };
    if d.roles.recipe.is_some_and(|r| !d.seen(d.structs[r].module)) {
        d.roles.recipe = None;
    }
    let unseen = |s: &StructId| !d.seen(d.structs[s].module);
    if d.member_types.values().any(unseen) {
        let kept = (d.member_types.iter()).filter(|(_, s)| !unseen(s));
        d.member_types = Arc::new(kept.map(|(m, s)| (*m, *s)).collect());
    }
    // Each module's items as their forms, read once (only this layer's modules are read).
    let mut unknown_marks = Vec::new();
    // A struct a fn body declares is read with the module's, under a name no path can write,
    // so its derives and fields are made like a top-level struct's; its block alone names it.
    let mut local_names: HashMap<Sym, (Sym, Span)> = HashMap::new();
    let read: Vec<Vec<(ItemId, Form)>> = (mods.iter().enumerate())
        .map(|(mi, m)| match building[mi] {
            true => {
                let (mut forms, unknown, locals) = match std {
                    Some(s) => s.reads[mi].joined(&mut d.syms),
                    None => read_forms(&mut d.syms, m),
                };
                unknown_marks.extend(unknown.into_iter().map(|u| (ModId(mi), u)));
                for (item, mut f) in locals {
                    if let Form::Struct(sd) = &mut f {
                        let key = format!("{}@{item:?}@{}", d.syms.text(sd.name), sd.span.start);
                        let key = d.syms.intern(&key);
                        local_names.insert(key, (sd.name, sd.span));
                        sd.name = key;
                    }
                    forms.push((item, f));
                }
                forms
            }
            // A std component sees every std module's forms, for the facts std makes whole
            // (derives, comparisons, conversions, positions); it builds only its own.
            false => match std {
                Some(s) => s.reads[mi].joined(&mut d.syms).0,
                None => Vec::new(),
            },
        })
        .collect();
    for (m, (item, x)) in &unknown_marks {
        let mut found = Vec::new();
        super::attr_rules::unknown(item, x, &mut found);
        match *m == d.program {
            true => d.errors.extend(found),
            false => d.module_errors[m.0].extend(found),
        }
    }
    if is_program {
        let values = (read[n - 1].iter())
            .filter_map(|(item, f)| top_value_of(&mut d.syms, item, f))
            .collect();
        d.top_values = Arc::new(values);
    }
    let (mut own, mut public) = match base {
        Some(b) => (b.own.clone(), b.public.clone()),
        None => (Layer::default(), Layer::default()),
    };
    while own.len() < n {
        own.push(HashMap::new());
        public.push(HashSet::new());
    }
    let mut main = Vec::new();
    // Pass 1: names, so signatures can mention later declarations.
    let mut pending: Vec<(ModId, ItemId, &Form, Option<Named>)> = Vec::new();
    // The core's `use` lines, for its view made again over a program's records.
    let mut imports: Vec<(ModId, UseForm)> = match core.is_some_and(|c| !building[c.0]) {
        false => Vec::new(),
        true => (core.iter())
            .flat_map(|&c| mods[c.0].items.iter().map(move |it| (c, it)))
            .filter_map(|(c, it)| match it.item.decl() {
                Some(cpl_next_syntax::ast::Decl::Use(u)) => {
                    Some((c, UseForm::read(it.item.is_pub(), &u)))
                }
                _ => None,
            })
            .collect(),
    };
    let mut aliases: Vec<(
        ModId,
        SourceId,
        String,
        Vec<Sym>,
        cpl_next_syntax::ast::Type,
    )> = Vec::new();
    let mut enums: Vec<(usize, String, Vec<String>, Vec<i64>)> = Vec::new();
    // Every record shape the program and its modules write is a core struct (R02.5.2).
    // A program's are those std does not write.
    let mut shapes = base.map_or_else(Vec::new, |b| b.shapes.clone());
    // The group holding the core makes every record shape std writes (std_shapes).
    let all_records = std.is_some() && core.is_some_and(|c| building[c.0]);
    let at: Vec<usize> = (0..mods.len())
        .filter(|&i| building[i] || all_records)
        .collect();
    let per: Vec<Arc<crate::records::Written>> = match std {
        Some(s) => at.iter().map(|&mi| s.records[mi].clone()).collect(),
        None => {
            let variadics = crate::records::variadics(mods);
            (0..built.len())
                .map(|i| Arc::new(crate::records::written(&built[i..=i], &variadics)))
                .collect()
        }
    };
    // Std's: each shape it writes, and the modules that write it.
    let mut writers: HashMap<Vec<String>, Vec<ModId>> = HashMap::new();
    for (i, w) in per.iter().enumerate().filter(|_| std.is_some()) {
        for s in &w.shapes {
            writers.entry(s.clone()).or_default().push(ModId(at[i]));
        }
    }
    let union = |each: &dyn Fn(&crate::records::Written) -> Vec<Vec<String>>| {
        (per.iter().flat_map(|w| each(w))).collect::<std::collections::BTreeSet<_>>()
    };
    let mut written: Vec<Vec<String>> = union(&|w| w.shapes.iter().cloned().collect())
        .into_iter()
        .collect();
    let mut forms = base.map_or_else(Vec::new, |b| b.forms.clone());
    let all_forms = (per.iter().flat_map(|w| w.forms.iter().cloned()))
        .collect::<std::collections::BTreeSet<_>>();
    let new_forms: Vec<crate::records::Form> = (all_forms.into_iter())
        .filter(|f| forms.binary_search(f).is_err())
        .collect();
    let old_forms = forms.clone();
    forms.extend(new_forms.iter().cloned());
    forms.sort();
    // What a `without` makes of a record is a record too (R08.4.1).
    let known: Vec<Vec<String>> = shapes.iter().chain(&written).cloned().collect();
    written.extend(crate::records::derived(&forms, &known));
    let new_shapes: Vec<Vec<String>> = (written.iter())
        .filter(|s| shapes.binary_search(s).is_err())
        .cloned()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    // A record is the program's when a module it loads writes it.
    for (shape, by) in base.iter().flat_map(|b| &b.writers) {
        if !by.iter().any(|m| d.seen(*m)) && !written.contains(shape) {
            let core_own = core.and_then(|c| own[c.0].get(&crate::records::name(shape)));
            if let Some(Named::Struct(s)) = core_own {
                d.unseen_records.insert(*s);
            }
        }
    }
    shapes.extend(new_shapes.iter().cloned());
    shapes.sort();
    let mut rows = base.map_or_else(Vec::new, |b| b.rows.clone());
    let new_rows: Vec<Vec<String>> = (union(&|w| w.rows.iter().cloned().collect()).into_iter())
        .filter(|r| rows.binary_search(r).is_err())
        .collect();
    let old_rows = rows.clone();
    rows.extend(new_rows.iter().cloned());
    rows.sort();
    // The core's generated declarations: each new record shape's struct, row trait and
    // `without` trait (R02.5.2, R08.4.1), as forms of the core's first item.
    let at = Span::new(0, 0);
    let records: Vec<(ItemId, Form)> = match core.and_then(|c| mods[c.0].items.first()) {
        Some(it) => {
            let syms = &mut d.syms;
            let mut fs: Vec<Form> = (crate::records::structs(&new_shapes, syms, at).into_iter())
                .map(Form::Struct)
                .collect();
            fs.extend(
                crate::records::row_traits(&new_rows, syms, at)
                    .into_iter()
                    .map(Form::Trait),
            );
            fs.extend(
                (crate::records::without_traits(&new_forms, syms, at).into_iter()).map(Form::Trait),
            );
            fs.into_iter().map(|f| (it.id.clone(), f)).collect()
        }
        None => Vec::new(),
    };
    let std_read: &[Vec<(ItemId, Form)>] = base.map_or(&[], |b| &b.read[..]);
    let forms_of: Vec<&[(ItemId, Form)]> = (0..mods.len())
        .map(|mi| match !building[mi] && read[mi].is_empty() {
            true => std_read.get(mi).map_or(&[][..], |v| &v[..]),
            false => &read[mi][..],
        })
        .collect();
    let all: Vec<&Form> = (forms_of.iter())
        .flat_map(|fs| fs.iter().map(|(_, f)| f))
        .chain(records.iter().map(|(_, f)| f))
        .collect();
    let homed: Vec<(ModId, &Form)> = (forms_of.iter().enumerate())
        .flat_map(|(mi, fs)| fs.iter().map(move |(_, f)| (ModId(mi), f)))
        .collect();
    let each = crate::synth::derive_each(&homed);
    let cmp = comparisons(&all);
    let convert = crate::synth::convert_marked(&all);
    let positions = crate::records::positions(&all);
    // Only a derive that rebuilds its value copies the `@cache` fields.
    let impl_of = |v: Vec<(ItemId, String, ImplForm)>, caches: bool| {
        v.into_iter()
            .map(move |(i, n, s)| (i, n, Form::Impl(s), Asks::Fields { caches }))
    };
    let mut derived: Vec<Vec<(ItemId, String, Form, Asks)>> = Vec::new();
    for (mi, fs) in forms_of.iter().enumerate() {
        // Std's modules get only what a program's records add.
        let ours = building[mi];
        let rest = matches!(derives, Derives::Rest);
        let each: Vec<_> = (each.iter())
            .filter(|(_, home, _)| derives.keeps(*home))
            .cloned()
            .collect();
        // The rest are what std's groups could not derive: no comparison is among them.
        let cmp = if rest { &[][..] } else { &cmp[..] };
        let core_records = match rest {
            true => base.map_or(&[][..], |b| &b.records[..]),
            false => &records[..],
        };
        let made_here = match (Some(ModId(mi)) == core, ours || rest) {
            (true, _) => module_derived(core_records, &each, cmp, &mut d.syms),
            (false, true) => module_derived(fs, &each, cmp, &mut d.syms),
            (false, false) => Vec::new(),
        };
        let made_here: Vec<_> = (made_here.into_iter())
            .filter(|(_, n, imp, _)| !rest || !d.has_derived(&own, mi, n, imp))
            .collect();
        let mut made: Vec<(ItemId, String, Form, Asks)> = (made_here.into_iter())
            .map(|(i, n, s, caches)| (i, n, Form::Impl(s), Asks::Fields { caches }))
            .collect();
        if let (true, Some((id, _))) = (Some(ModId(mi)) == core, records.first()) {
            let syms = &mut d.syms;
            let impls = crate::records::domain_impls(positions.as_ref(), &new_shapes, syms, at);
            made.extend(impls.into_iter().map(|(n, imp)| {
                (
                    id.clone(),
                    n,
                    Form::Impl(imp),
                    Asks::Fields { caches: false },
                )
            }));
            // Each new row over every shape, and std's rows over the new shapes.
            let rows_of =
                |rs: &[Vec<String>], syms: &mut crate::sym::Syms| -> Vec<(ItemId, Form)> {
                    (crate::records::row_traits(rs, syms, at).into_iter())
                        .map(|t| (id.clone(), Form::Trait(t)))
                        .collect()
                };
            let rows = rows_of(&new_rows, syms);
            made.extend(impl_of(
                crate::synth::field_trait_impls(&rows, &shapes, syms),
                false,
            ));
            if !new_shapes.is_empty() {
                let old = rows_of(&old_rows, syms);
                made.extend(impl_of(
                    crate::synth::field_trait_impls(&old, &new_shapes, syms),
                    false,
                ));
            }
            let mut without = crate::records::without_impls(&new_forms, &shapes, syms, at);
            without.extend(crate::records::without_impls(
                &old_forms,
                &new_shapes,
                syms,
                at,
            ));
            made.extend(
                without
                    .into_iter()
                    .map(|(n, imp)| (id.clone(), n, Form::Impl(imp), Asks::Written)),
            );
        }
        // A module this group neither builds nor reads has no view here to name its traits in.
        if ours || (!new_shapes.is_empty() && derives.keeps(ModId(mi))) {
            let shapes = if ours { &shapes } else { &new_shapes };
            made.extend(impl_of(
                crate::synth::field_trait_impls(fs, shapes, &mut d.syms),
                false,
            ));
        }
        if let Some(c) = convert.filter(|_| ours) {
            let made_c = crate::synth::enum_conversions(fs, c, positions.as_ref(), &mut d.syms);
            made.extend(impl_of(made_c, false));
        }
        derived.push(made);
    }
    let mut tables_at = Vec::new();
    for (w, home, at) in crate::synth::memo_tables(&forms_of, &mut d.syms) {
        d.memo_homes.insert(w, home);
        tables_at.push((home, at));
    }
    // Each enum as structs: its own and one per variant (R02.7).
    let mut synth: Vec<Vec<(ItemId, Form)>> = vec![Vec::new(); mods.len()];
    if let Some(c) = core {
        synth[c.0].extend(records.iter().cloned());
    }
    for mi in (0..n).filter(|&mi| building[mi]) {
        let mut twice = Vec::new();
        super::attr_rules::form_lints(&read[mi], &d.syms, &mut twice);
        match ModId(mi) == d.program {
            true => d.errors.extend(twice),
            false => d.module_errors[mi].extend(twice),
        }
    }
    for mi in (0..n).filter(|&mi| building[mi]) {
        for (k, (item, f)) in read[mi].iter().enumerate() {
            let mut placed = Vec::new();
            super::attr_rules::check_form(f, item, &mut placed);
            match ModId(mi) == d.program {
                true => d.errors.extend(placed),
                false => d.module_errors[mi].extend(placed),
            }
            let Form::Enum(e) = f else {
                continue;
            };
            let errors = crate::synth::enum_tags(item, &mods[mi].items[k].item, e, &d.syms);
            match ModId(mi) == d.program {
                true => d.errors.extend(errors),
                false => d.module_errors[mi].extend(errors),
            }
            let vs = e
                .variants
                .iter()
                .map(|v| d.text(v.name).to_string())
                .collect();
            let values = (0..e.variants.len() as i64).collect();
            enums.push((mi, d.text(e.name).to_string(), vs, values));
            let structs = enum_structs(e, &mut d.syms);
            synth[mi].extend(structs.into_iter().map(|s| (item.clone(), Form::Struct(s))));
        }
    }
    for mi in 0..mods.len() {
        let mid = ModId(mi);
        if !building[mi] && synth[mi].is_empty() {
            continue;
        }
        if building[mi] {
            for h in crate::items::items(&mods[mi]) {
                public[mi].extend(h.exports().map(str::to_string));
            }
        }
        for (_, f) in &synth[mi] {
            if let (true, Some(n)) = (f.public(), f.name()) {
                public[mi].insert(d.text(n).to_string());
            }
        }
        let written = (read[mi].iter()).filter(|(_, f)| !matches!(f, Form::Enum(_)));
        for (item, f) in written.chain(synth[mi].iter()) {
            match f {
                Form::Struct(sd) => {
                    let id = super::names::name_struct(&mut d, &mut own[mi], mid, item, sd);
                    if let Some(&(name, at)) = local_names.get(&sd.name) {
                        d.structs[id].name = d.text(name).to_string();
                        Arc::make_mut(&mut d.local_structs).insert((item.clone(), at.start), id);
                    }
                    pending.push((mid, item.clone(), f, Some(Named::Struct(id))));
                }
                Form::Trait(t) => {
                    let id = super::names::name_trait(&mut d, &mut own[mi], mid, item, t);
                    pending.push((mid, item.clone(), f, Some(Named::Trait(id))));
                }
                // `type Z = Mod(p)` runs where the program writes it (R11.1.1).
                Form::Alias(a) if mid == d.program && super::tyconv::takes_values(&a.ty) => {
                    main.push(item.clone())
                }
                Form::Alias(a) => {
                    for x in a.attrs.iter().filter(|x| {
                        !matches!(
                            x.attr,
                            Decorator::Lint | Decorator::Stress | Decorator::OnUnimplemented
                        )
                    }) {
                        let e = Msg::at(
                            item.at(super::names::attr_at(x, a.span)),
                            Unbuilt::Decorator {
                                name: x.attr.name().to_string(),
                            },
                        );
                        d.module_errors[mi].push(e);
                    }
                    let name = d.text(a.name).to_string();
                    own[mi].insert(name.clone(), Named::Alias(d.aliases.next_id(item)));
                    let generics = a.generics.clone();
                    let at = item.at(Span::new(a.span.start, a.span.start));
                    aliases.push((mid, at, name, generics, a.ty.clone()));
                }
                // A program's `@memo(word)` fn is a statement of its top level, whose table
                // lives per test case; check makes the fn that answers from it (R06.4.1).
                Form::Fn(f) if mid == d.program && memo_keyed(f, &d.memo_homes, &mut d.syms) => {
                    main.push(item.clone())
                }
                Form::Fn(_) | Form::Impl(_) => pending.push((mid, item.clone(), f, None)),
                Form::Const {
                    name,
                    ty,
                    value: Some(init),
                    ..
                } => {
                    let name = d.text(*name).to_string();
                    own[mi].insert(name.clone(), Named::Const(d.consts.next_id(item)));
                    let ty = ty.clone();
                    d.consts.push(
                        item,
                        LibConst {
                            module: mid,
                            name,
                            item: item.clone(),
                            ty,
                            init: init.clone(),
                        },
                    );
                    // The program's top level still runs in order: a directive on the `const`
                    // (`@!multitest`) divides the file there.
                    if mid == d.program {
                        main.push(item.clone());
                    }
                }
                Form::Use(u) => imports.push((mid, u.clone())),
                Form::Context { name, fields } => {
                    let id = d.contexts.next_id(item);
                    let name = d.text(*name).to_string();
                    own[mi].insert(name.clone(), Named::Context(id));
                    d.contexts.push(
                        item,
                        ContextDecl {
                            module: mid,
                            name,
                            fields: fields.clone(),
                        },
                    );
                }
                other if mid != d.program => {
                    let e = Unbuilt::LibraryItem {
                        kind: other.kind().to_string(),
                    };
                    match other.name() {
                        Some(n) => {
                            own[mi].insert(d.text(n).to_string(), Named::Refused(d.refused.len()));
                            d.refused.push(e);
                        }
                        None => d.module_errors[mi].push(e.into()),
                    }
                }
                _ => main.push(item.clone()),
            }
        }
    }
    for (mi, name, vs, values) in enums {
        let Some(Named::Struct(id)) = own[mi].get(&name).copied() else {
            continue;
        };
        d.structs[id].values = values;
        let vs = (vs.into_iter())
            .filter_map(|v| match own[mi].get(&format!("{name}.{v}")) {
                Some(Named::Struct(p)) => Some((d.syms.intern(&v), *p)),
                _ => None,
            })
            .collect();
        d.structs[id].variants = vs;
    }
    // What each made impl asks of its struct's parameters, by the impl it is.
    let mut asking: HashMap<*const Form, Asks> = HashMap::new();
    for (mi, made) in derived.iter().enumerate() {
        for (item, name, s, asks) in made {
            asking.insert(s, *asks);
            // A record is core's struct wherever its impl is written.
            let record = |n: &Named| matches!(n, Named::Struct(s) if d.structs[s].record);
            let found = own[mi]
                .get(name)
                .or_else(|| core.and_then(|c| own[c.0].get(name)).filter(|n| record(n)));
            let n = match s {
                Form::Impl(imp) => match &imp.self_ty {
                    TyForm::Named(_, args) => args.len(),
                    _ => 0,
                },
                _ => 0,
            };
            if let Some(Named::Struct(id)) = found.copied() {
                let id = super::tyconv::by_arity(&d.struct_arity, id, n);
                pending.push((ModId(mi), item.clone(), s, Some(Named::Struct(id))));
            }
        }
    }
    let program = d.program.0;
    // A module the program does not load is no module to it.
    let names: Vec<String> = (d.module_names.iter().enumerate())
        .map(|(i, m)| match d.seen(ModId(i)) {
            true => m.clone(),
            false => String::new(),
        })
        .collect();
    let core_too = !records.is_empty() && core.is_some_and(|c| !building[c.0]);
    export_free_forms(&d, &mut own, &mut public);
    let sc = Scopes {
        own: &own,
        public: &public,
        names: &names,
        imports: &imports,
        prelude,
        within: &within,
        core,
    };
    remake_views(&mut d, &sc, building, core_too, false);
    // A product's record is a core struct, so the program's domains are placed once the views are.
    if is_program {
        for (id, f) in &read[n - 1] {
            let Form::Domain(dd) = f else {
                continue;
            };
            let Some(name) = dd.name() else {
                continue;
            };
            let name = name.text().to_string();
            let t = dd.size().and_then(|def| product(&mut d, id, &name, &def));
            let k = d.syms.intern(&name);
            if !d.top_doms.contains_key(&k) {
                let t = t.unwrap_or_else(|| d.new_dom(id));
                d.top_doms.insert(k, t);
            }
        }
    }
    export_free_forms(&d, &mut own, &mut public);
    let made: Vec<AliasDecl> = aliases
        .into_iter()
        .map(|(m, at, name, generics, ty)| {
            let sc = Scopes {
                own: &own,
                public: &public,
                names: &names,
                imports: &imports,
                prelude,
                within: &within,
                core,
            };
            let mut v = outer_view(&sc, m.0, in_program[m.0], None, None);
            let outside = v.get(&name).copied();
            v.extend(own[m.0].iter().map(|(n, x)| (n.clone(), *x)));
            if let Some(x) = outside {
                v.insert(name.clone(), x);
            }
            let v = by_sym(&mut d.syms, v);
            AliasDecl {
                name,
                module: m,
                at,
                generics,
                ty,
                names: v,
                program: m.0 == program,
            }
        })
        .collect();
    for a in made {
        let item = a.at.item.clone();
        d.aliases.push(&item, a);
    }
    for (id, a) in d.aliases.ids().zip(d.aliases.iter()).skip(aliases_from) {
        if alias_cycle(&d, &d.syms, id) {
            d.module_errors[a.module.0].push(Msg::at(
                a.at.clone(),
                Msg::verdict(
                    cpl_diag::codes::ALIAS_CYCLE,
                    format!(
                        "type alias `{}` is defined by itself, so it names no type",
                        a.name
                    ),
                ),
            ));
        }
    }
    // Struct fields first, to a fixed point: a struct holding a struct with function fields has those sets too.
    loop {
        let mut changed = false;
        for (mid, _, s, id) in &pending {
            let (Form::Struct(sd), Some(Named::Struct(id))) = (s, id) else {
                continue;
            };
            let n = super::structs::struct_sets(&mut d, *mid, sd);
            if Arc::make_mut(&mut d.struct_sets).insert(*id, n) != Some(n) {
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // Then their default type arguments, which name its earlier parameters and any struct.
    for (mid, _, s, id) in &pending {
        if let (Form::Struct(sd), Some(Named::Struct(id))) = (s, id) {
            super::structs::struct_defaults(&mut d, *mid, *id, sd);
        }
    }
    // Traits first, for the defaults every use of one reads; impls last, for their trait's fns.
    let pass = |s: &Form, id: &Option<Named>| match s {
        Form::Trait(_) => 0,
        Form::Impl(_) if id.is_some() => 3,
        Form::Impl(_) => 2,
        _ => 1,
    };
    pending.sort_by_key(|(_, _, s, id)| pass(s, id));
    // A derived impl waits for its fields' types' impls, and is never made if one lacks it.
    let mut queue = pending;
    let (mut round, mut stamped, mut made) = (0, d.fns.len(), (0, 0));
    let mut fns_seen = false;
    loop {
        let mut wait = Vec::new();
        let before = queue.len();
        for (mid, item, s, id) in std::mem::take(&mut queue) {
            let mi = mid.0;
            for r in stamped..d.fns.len() {
                let k = d.fns.id_at(r);
                d.fns[k].made = made;
            }
            (stamped, made) = (d.fns.len(), (round, pass(s, &id)));
            // An impl head's `type_of(f)` may name a fn another module declares and this one
            // imports, so the views take every fn before the first impl.
            if !fns_seen && pass(s, &id) >= 2 {
                fns_seen = true;
                export_free_forms(&d, &mut own, &mut public);
                let sc = Scopes {
                    own: &own,
                    public: &public,
                    names: &names,
                    imports: &imports,
                    prelude,
                    within: &within,
                    core,
                };
                remake_views(&mut d, &sc, building, core_too, false);
            }
            match (s, id) {
                (Form::Struct(sd), Some(Named::Struct(id))) => {
                    let before = d.errors.len();
                    super::structs::struct_body(&mut d, mid, &item, id, sd);
                    // A body's struct whose fields name what only its block has (a domain it
                    // declares, its fn's parameters) waits on the block: the checker refuses it.
                    if local_names.contains_key(&sd.name) && d.errors.len() > before {
                        d.errors.truncate(before);
                        Arc::make_mut(&mut d.local_structs).retain(|_, s| *s != id);
                    }
                }
                (Form::Trait(t), Some(Named::Trait(id))) => {
                    super::structs::trait_body(&mut d, mid, &item, id, t)
                }
                (Form::Impl(form), id) => match &form.trait_ {
                    Some(tr) => {
                        // A derived impl asks its fields' types for the trait, and a domain's
                        // `Domain` and `Ordered` impls are rows: make the ones declared so far.
                        d.add_domain_rows();
                        let of = super::trait_impl::Of {
                            mid,
                            item: &item,
                            form,
                            tr,
                            derived_for: id,
                            asks: (asking.get(&(s as *const _)).copied())
                                .unwrap_or(Asks::Fields { caches: false }),
                            impls_from,
                            top: forms_of[mi],
                        };
                        if let super::trait_impl::Made::Wait =
                            super::trait_impl::trait_impl(&mut d, of)
                        {
                            wait.push((mid, item, s, id));
                        }
                    }
                    None => {
                        // Inherent methods live in their type's module only (R08.1.3).
                        let (name, at) = match &form.self_ty {
                            TyForm::Written(cpl_next_syntax::ast::Type::Path(p)) => {
                                let segs: Vec<String> =
                                    p.segments().map(|t| t.text().to_string()).collect();
                                (segs.join("."), p.syntax().span())
                            }
                            TyForm::Named(n, _) => (d.text(*n).to_string(), form.span),
                            _ => continue,
                        };
                        let Some(t) = d.struct_named(ModId(mi), &name) else {
                            continue;
                        };
                        if d.s(t).module != mid {
                            d.misdeclared.push((
                                item.at(Span::new(at.start, at.start)),
                                cpl_diag::codes::UNSUPPORTED,
                                format!("`{name}` is declared in another module; its inherent methods live there"),
                            ));
                            continue;
                        }
                        inherent_impl(&mut d, mid, item, t, form);
                    }
                },
                (Form::Fn(f), _) => {
                    let fid = add_fn(&mut d, mid, item.clone(), f, FREE);
                    let name = d.text(f.name).to_string();
                    let before = own[mi].insert(name.clone(), Named::Fn(fid));
                    Arc::make_mut(&mut d.views[mi]).insert(f.name, Named::Fn(fid));
                    if public[mi].contains(&name) && d.f(fid).self_ty.is_some() {
                        d.methods.entry(f.name).or_default().push(fid);
                    }
                    if let Some(Named::Fn(first)) = before {
                        if d.join_overloads(first, fid, &item, f.span) {
                            own[mi].insert(name, Named::Fn(first));
                            Arc::make_mut(&mut d.views[mi]).insert(f.name, Named::Fn(first));
                        }
                    }
                }
                _ => {}
            }
        }
        if wait.is_empty() || wait.len() == before {
            break;
        }
        round += 1;
        queue = wait;
    }
    for r in stamped..d.fns.len() {
        let k = d.fns.id_at(r);
        d.fns[k].made = made;
    }
    export_free_forms(&d, &mut own, &mut public);
    let sc = Scopes {
        own: &own,
        public: &public,
        names: &names,
        imports: &imports,
        prelude,
        within: &within,
        core,
    };
    remake_views(&mut d, &sc, building, core_too, true);
    // Each fn's body as body_of reads it, a written body or an impl `let`'s value alike.
    let mut bodies = HashMap::new();
    for it in built.iter().flat_map(|m| m.items.iter()) {
        for &id in d.fns_of(&it.id) {
            if let Some(b) = body_of(&d, id, &it.item) {
                bodies.insert(id, b);
            }
        }
    }
    domain_params(&mut d, fns_from, &bodies);
    super::value_params::infer_values(&mut d.fns, &d.structs, &d.impls, fns_from);
    fresh_results(&mut d);
    let lookup = Impls::of(&d);
    let unmet: Vec<_> = (d.impls.iter().skip(impls_from))
        .flat_map(|im| supertraits_unmet(&lookup, im))
        .collect();
    d.misdeclared.extend(unmet);
    // A program's lookups go through only the impls it sees.
    let dead: HashSet<ImplId> = (d.impls.ids().zip(d.impls.iter()))
        .filter(|(_, im)| !d.live(im))
        .map(|(k, _)| k)
        .collect();
    if is_program {
        for ks in (d.impls_by_trait.values_mut()).chain(d.impls_by_member.values_mut()) {
            ks.retain(|k| !dead.contains(k));
        }
    }
    // A `@memo_table` struct is the table through its impl of `MemoTable` (R06.4.1).
    for ((home, name), at) in tables_at
        .into_iter()
        .filter(|((h, _), _)| building[*h] && d.roles.memo_table.is_some())
    {
        let Some(Named::Struct(t)) = own[home].get(d.syms.text(name)).copied() else {
            continue;
        };
        let rows = d.roles.memo_table.and_then(|tr| d.impls_by_trait.get(&tr));
        let filled = (rows.into_iter().flatten())
            .any(|k| matches!(d.impls[*k].for_, Ty::Struct(s, ..) if s == t));
        if !filled {
            let n = d.syms.text(name);
            d.misdeclared.push((
                at,
                cpl_diag::codes::MEMO_TABLE_WITHOUT_IMPL,
                format!(
                    "`@memo_table` struct `{n}` has no impl of `MemoTable`; write `impl MemoTable<K, R> for {n}<K, R>:` holding its `get` and `set`"
                ),
            ));
        }
    }
    // Each role trait's members, which check reaches by `RoleMember`, not by their text.
    for m in RoleMember::ALL {
        let (role, name) = m.spelling();
        let role = Role::ALL.into_iter().find(|r| r.name() == role);
        let tr = role.and_then(|r| crate::views::RoleRows::role_trait(&d, r));
        let found = (tr.zip(d.syms.get(name)))
            .and_then(|(tr, s)| d.traits[tr].methods.get(&s).map(|f| (s, *f)));
        if let Some(found) = found {
            d.role_members.insert(m, found);
        }
    }
    // The program's own declaration errors are said at once; every other module's stay with
    // their item or module until the program reaches it. A fn whose refusal is said is the error.
    let ours: Vec<bool> = (0..d.module_errors.len())
        .map(|m| d.of_program(ModId(m)))
        .collect();
    for i in d.structs.ids() {
        if ours[d.structs[i].module.0] {
            let errors = d.item_errors.structs.remove(&i).unwrap_or_default();
            d.errors.extend(errors);
        }
    }
    for i in d.traits.ids() {
        if ours[d.traits[i].module.0] {
            let errors = d.item_errors.traits.remove(&i).unwrap_or_default();
            d.errors.extend(errors);
        }
    }
    for i in d.fns.ids() {
        if d.item_errors.of_fn(i).iter().any(|e| e.refusal.is_some()) {
            d.refused_fns.insert(i);
        }
        if ours[d.fns[i].module.0] {
            let errors = d.item_errors.fns.remove(&i).unwrap_or_default();
            d.errors.extend(errors);
        }
    }
    for m in (0..ours.len()).filter(|m| ours[*m]) {
        let errors = std::mem::take(&mut d.module_errors[m]);
        d.errors.extend(errors);
    }
    d.rank_impls();
    d.marks_by = super::MarkIndex::of(&d);
    for (&n, t) in &d.top_doms {
        if let Ty::Dom(i) = t {
            let at = d.top_dom_names.entry(i.clone()).or_insert(n);
            if d.syms.text(n) < d.syms.text(*at) {
                *at = n;
            }
        }
    }
    let layer = Prepared {
        read: Arc::new(read),
        d,
        own,
        public,
        shapes,
        rows,
        forms,
        writers,
        records: (base.iter().flat_map(|b| b.records.iter()))
            .chain(records.iter())
            .cloned()
            .collect(),
    };
    (layer, main)
}

/// Each module's view, made again where this layer changes it: every module's for std, and for
/// a program its own modules' and, when its records add to the core, the core's. The names the
/// `names` keyed by their syms, interned in name order: a map's own order differs run to run,
/// and the syms, so the declarations, must not.
fn by_sym<X, C: FromIterator<(Sym, X)>>(
    syms: &mut crate::sym::Syms,
    names: impl IntoIterator<Item = (String, X)>,
) -> C {
    let mut ns: Vec<(String, X)> = names.into_iter().collect();
    ns.sort_by(|a, b| a.0.cmp(&b.0));
    ns.into_iter().map(|(n, x)| (syms.intern(&n), x)).collect()
}

/// program's views miss are kept with their module the `first` time each is made.
fn remake_views(d: &mut Decls, sc: &Scopes, building: &[bool], core_too: bool, first: bool) {
    for mi in 0..sc.names.len() {
        if !building[mi] && !(Some(ModId(mi)) == d.core && core_too) {
            continue;
        }
        let mut missed = Vec::new();
        // Only a program gets the prelude (R11.3.1). A library module a program slices misses
        // what the program does not reach; the program's own modules are built whole.
        let program = d.of_program(ModId(mi));
        let e = (first && building[mi] && program).then_some(&mut missed);
        let mut ambiguous = HashSet::new();
        let v = view(sc, mi, program, e, &mut ambiguous);
        d.module_errors[mi].extend(missed);
        let mut v: View = by_sym(&mut d.syms, v);
        let ambiguous: Vec<(Sym, ())> = by_sym(&mut d.syms, ambiguous.into_iter().map(|n| (n, ())));
        let mut ambiguous: HashSet<Sym> = ambiguous.into_iter().map(|(s, ())| s).collect();
        free_names(d, sc, mi, &mut v, &mut ambiguous);
        let exports = Arc::new(by_sym(&mut d.syms, export_map(sc, mi)));
        d.exports
            .resize(d.exports.len().max(mi + 1), Arc::default());
        d.exports[mi] = exports;
        // A std group builds its modules over its imports': one of the modules between may be
        // none of them, and has no view yet.
        while d.views.len() <= mi {
            d.views.push(Arc::default());
        }
        d.ambiguous
            .resize(d.ambiguous.len().max(mi + 1), HashSet::new());
        d.views[mi] = Arc::new(v);
        d.ambiguous[mi] = ambiguous;
        let mut homes: Vec<(Sym, usize, Sym)> = (d.memo_homes.iter())
            .map(|(w, (home, name))| (*w, *home, *name))
            .collect();
        homes.sort_by(|a, b| d.syms.text(a.0).cmp(d.syms.text(b.0)));
        for (w, home, name) in homes {
            let name = d.syms.text(name);
            let t = (home < sc.own.len()).then(|| sc.own[home].get(name).copied());
            if let Some(t) = t.flatten() {
                let key = d.syms.intern(&crate::synth::memo_key(d.syms.text(w)));
                Arc::make_mut(&mut d.views[mi]).insert(key, t);
            }
        }
    }
}

/// Gives each module the `@free_form` method names of its `pub` traits as its own `pub` names,
/// so a `use` of the module slices one as it slices the module's fns (R01.10.1). A name two of
/// its traits give is neither's; a name the module declares itself stays its own.
fn export_free_forms(d: &Decls, own: &mut OwnNames, public: &mut PublicNames) {
    let mut by: HashMap<(usize, Sym), Vec<FnId>> = HashMap::new();
    for (f, (t, name)) in &d.free_forms {
        let tr = &d.traits[t];
        let m = tr.module.0;
        if m < public.len() && public[m].contains(&tr.name) {
            by.entry((m, *name)).or_default().push(*f);
        }
    }
    let mut by: Vec<_> = by.into_iter().collect();
    by.sort_by(|((m, a), _), ((n, b), _)| (m, d.syms.text(*a)).cmp(&(n, d.syms.text(*b))));
    for ((m, name), fs) in by {
        let text = d.syms.text(name).to_string();
        match (&fs[..], own[m].get(&text)) {
            ([f], None) => {
                own[m].insert(text.clone(), Named::Fn(*f));
                public[m].insert(text);
            }
            ([_, _, ..], Some(Named::Fn(g))) if d.free_forms.contains_key(g) => {
                own[m].remove(&text);
                public[m].remove(&text);
            }
            _ => {}
        }
    }
}

/// A view gains each `@free_form` method of a trait it has, under the method's name, at the
/// trait's own level: a trait the module declares gives a name no import hides, an imported
/// one an imported name, and a prelude one a prelude name. At its level an ordinary name of
/// the spelling wins, except that two explicit imports of it, or two traits' methods, are
/// ambiguous (R01.10.1, R11.2.3).
fn free_names(d: &Decls, sc: &Scopes, mi: usize, v: &mut View, ambiguous: &mut HashSet<Sym>) {
    const OWN: u8 = 3;
    const IMPORTED: u8 = 2;
    let level = |n: Sym| {
        let n = d.syms.text(n);
        let named = |s: &UseForm| match (s.glob, s.names.is_empty()) {
            (false, false) => s.names.iter().any(|x| x == n),
            (false, true) => s.path.last().is_some_and(|x| x == n),
            (true, _) => false,
        };
        if sc.own[mi].contains_key(n) {
            OWN
        } else if (sc.imports.iter()).any(|(m, s)| m.0 == mi && named(s)) {
            IMPORTED
        } else {
            1
        }
    };
    let mut traits: HashMap<TraitId, u8> = HashMap::new();
    for (n, x) in v.iter() {
        if let Named::Trait(t) = x {
            let l = traits.entry(*t).or_default();
            *l = (*l).max(level(*n));
        }
    }
    let mut found: HashMap<Sym, (u8, Vec<FnId>)> = HashMap::new();
    for f in d.fns.ids() {
        let Some((t, name)) = d.free_forms.get(&f) else {
            continue;
        };
        let Some(&l) = traits.get(t) else { continue };
        let at = found.entry(*name).or_default();
        if l > at.0 {
            *at = (l, Vec::new());
        }
        if l == at.0 {
            at.1.push(f);
        }
    }
    let mut found: Vec<_> = found.into_iter().collect();
    found.sort_by(|(a, _), (b, _)| d.syms.text(*a).cmp(d.syms.text(*b)));
    for (name, (l, fs)) in found {
        let have = (v.contains_key(&name) || ambiguous.contains(&name)).then(|| level(name));
        match (have, &fs[..]) {
            // `use m.{f}` already named this method.
            (Some(_), [f]) if v.get(&name) == Some(&Named::Fn(*f)) => {}
            (Some(h), _) if h > l || (h == l && h != IMPORTED) => {}
            (_, [f]) if have.is_none_or(|h| h < l) => {
                ambiguous.remove(&name);
                v.insert(name, Named::Fn(*f));
            }
            _ => {
                v.remove(&name);
                ambiguous.insert(name);
            }
        }
    }
}

/// `domain P = (A, B)` or `(a: A, b: B)` over domains declared above it, or over ranges: the
/// tuple or record of them (R04.2.10, R04.2.11). A range factor is a domain of its own, named `P.i`, which no program can write.
fn product(
    d: &mut Decls,
    item: &ItemId,
    name: &str,
    def: &cpl_next_syntax::ast::Expr,
) -> Option<Ty> {
    use cpl_next_syntax::ast::{AstNode, Expr};
    let (product, xs): (StructId, Vec<Expr>) = match def {
        Expr::Tuple(t) => {
            let xs: Vec<Expr> = t.syntax().children().filter_map(Expr::cast).collect();
            (*d.tuples.get(&xs.len())?, xs)
        }
        Expr::Record(r) => {
            let fs: Vec<_> = r.fields().collect();
            let names = (fs.iter())
                .map(|f| Some(f.name()?.text().to_string()))
                .collect::<Option<Vec<String>>>()?;
            let record = *d.records.get(&names)?;
            (record, fs.iter().map(|f| f.value()).collect::<Option<_>>()?)
        }
        _ => return None,
    };
    let dom = |x: &Expr| match x {
        Expr::Name(n) => Some(n.ident()?.text().to_string()),
        _ => None,
    };
    let fits = |x: &Expr| match x {
        Expr::Range(_) => true,
        _ => (dom(x).and_then(|n| d.syms.get(&n))).is_some_and(|n| d.top_doms.contains_key(&n)),
    };
    if !xs.iter().all(fits) {
        return None;
    }
    let mut parts = Vec::new();
    for (i, x) in xs.iter().enumerate() {
        parts.push(match dom(x).and_then(|n| d.syms.get(&n)) {
            Some(n) => d.top_doms[&n].clone(),
            None => {
                let t = d.new_dom(item);
                let k = d.syms.intern(&factor_name(name, i));
                d.top_doms.insert(k, t.clone());
                t
            }
        });
    }
    Some(Ty::Struct(product, parts, Vec::new()))
}

/// The bodies form `f` writes, in the order its fns are made.
/// The fns an item declares, in the order its form registers them.
fn member_fns(item: &cpl_next_syntax::ast::Item) -> Vec<cpl_next_syntax::ast::FnDecl> {
    use cpl_next_syntax::ast::Decl as D;
    let members = match item.decl() {
        Some(D::Fn(f)) => return vec![f],
        Some(D::Struct(s)) => s.members(),
        Some(D::Enum(e)) => e.members(),
        Some(D::Trait(t)) => t.members(),
        Some(D::Impl(i)) => i.members(),
        _ => None,
    };
    (members.iter())
        .flat_map(|m| m.fns().collect::<Vec<_>>())
        .collect()
}

/// The body `f` checks, read from `item`, the item that declares it: the written body in the
/// place `f` holds among the item's written fns, or the value of the impl's `let` it is the
/// getter of (R04.2.26). A generated or bodiless fn has none.
pub fn body_of(
    d: &dyn crate::views::Items,
    f: FnId,
    item: &cpl_next_syntax::ast::Item,
) -> Option<cpl_next_syntax::ast::FnBody> {
    use cpl_next_syntax::ast as next;
    let decl = d.f(f);
    match decl.body {
        Body::Written => {
            let rank = (d.fns_of(&decl.item).iter())
                .take_while(|g| **g != f)
                .filter(|g| matches!(d.f(**g).body, Body::Written))
                .count();
            // Its fns' bodies, then its laws' (`forms::laws`).
            let laws = match item.decl() {
                Some(next::Decl::Struct(s)) => s.members(),
                Some(next::Decl::Trait(t)) => t.members(),
                _ => None,
            };
            let laws = (laws.iter()).flat_map(|m| m.laws().collect::<Vec<_>>());
            (member_fns(item).into_iter())
                .filter_map(|g| g.body())
                .chain(laws.filter_map(|l| l.body().map(next::FnBody::Expr)))
                .nth(rank)
        }
        Body::Value => {
            let name = decl.name.as_str();
            let members = match item.decl() {
                Some(next::Decl::Impl(i)) => i.members(),
                _ => None,
            };
            let one_name = |l: &next::LetStmt| match &l.patterns().collect::<Vec<_>>()[..] {
                [next::Pattern::Path(p)] => match &p.segments().collect::<Vec<_>>()[..] {
                    [n] => n.text() == name,
                    _ => false,
                },
                _ => false,
            };
            (members.iter())
                .flat_map(|m| m.lets().collect::<Vec<_>>())
                .find(|l| one_name(l))
                .and_then(|l| l.value())
                .map(next::FnBody::Expr)
        }
        Body::Synth(_) | Body::None => None,
    }
}

/// The name of product `P`'s `i`th factor when it is written as a range.
pub fn factor_name(product: &str, i: usize) -> String {
    format!("{product}.{i}")
}

/// A marker names one declaration: a second, in any module, is a duplicate.
pub(super) fn again(item: &ItemId, at: Span, n: &str) -> Msg {
    let code = cpl_diag::codes::DUPLICATE_DEFINITION;
    Msg::at(
        item.at(at),
        Msg::verdict(code, format!("a second declaration marked `@{n}`")),
    )
}
pub(super) fn misplaced_role(item: &ItemId, at: SourceId, role: Option<Role>, kind: &str) -> Msg {
    let msg = match role {
        Some(r) => Msg::verdict(
            cpl_diag::codes::TYPE_MISMATCH,
            format!("`@role({})` is not filled by a {kind}", r.name()),
        ),
        None => Msg::verdict(
            cpl_diag::codes::UNRESOLVED_NAME,
            "`@role` names one of the roles of R11.6.1".to_string(),
        ),
    };
    let _ = item;
    Msg::at(at, msg)
}
pub(super) fn once<T>(slot: &mut Option<T>, id: T, dup: Msg, errors: &mut Vec<Msg>) {
    match slot {
        Some(_) => errors.push(dup),
        None => *slot = Some(id),
    }
}

/// The traits `==` and `<` call, with the method each calls and whether it is `==`: the
/// comparisons a struct derives field by field (R05.2.2).
fn comparisons(all: &[&Form]) -> Vec<(Sym, Sym, bool)> {
    (all.iter())
        .filter_map(|f| match f {
            Form::Trait(t) => Some(t),
            _ => None,
        })
        .filter_map(|t| {
            let op = (t.attrs.iter())
                .find(|a| a.attr == crate::attrs::Decorator::Operator)?
                .str_arg()?;
            let eq = match op.as_str() {
                "==" => true,
                "<" => false,
                _ => return None,
            };
            Some((t.name, operator_method(t)?, eq))
        })
        .collect()
}

/// The fn an `@operator` trait's operator calls: its first.
pub(super) fn operator_method(t: &super::forms::TraitForm) -> Option<Sym> {
    t.methods.first().map(|m| m.name)
}

/// What `@on_unimplemented("..", code: C)` says when a type lacks the trait's impl (R08.1.8).
pub(super) fn unimplemented(
    item: &ItemId,
    attrs: &[super::forms::AttrForm],
    errors: &mut Vec<Msg>,
) -> Unimplemented {
    match (attrs.iter())
        .find(|a| a.attr == crate::attrs::Decorator::OnUnimplemented)
        .and_then(|a| a.node.as_ref())
    {
        Some(node) => said(item, node, Decorator::OnUnimplemented, errors),
        None => Unimplemented::default(),
    }
}

/// The message and `code:` a library's diagnostic decorator gives, `@on_unimplemented`'s,
/// `@reject`'s or `@on_destructure`'s, with the last's `fix:`; `@reject`'s `when:` is read
/// apart (R06.4.17).
pub(super) fn said(
    item: &ItemId,
    node: &cpl_next_syntax::ast::Decorator,
    d: Decorator,
    errors: &mut Vec<Msg>,
) -> Unimplemented {
    use cpl_next_syntax::grammar::SaidArg;
    use cpl_next_syntax::literal::{string_parts, StrPart};
    use cpl_next_syntax::{ast as next, TokenKind};
    let mut out = Unimplemented::default();
    let args: Vec<next::Arg> = node.args().map(|l| l.args().collect()).unwrap_or_default();
    for a in args {
        let label = a.label().map(|l| l.text().to_string());
        let arg = label.as_deref().map(SaidArg::of);
        if d == Decorator::Reject && arg == Some(Some(SaidArg::When)) {
            continue;
        }
        let value = a.value();
        // A message with a `{T}` hole is parsed into text pieces around it, so it is read whole.
        let text = match &value {
            Some(next::Expr::Literal(l)) => (l.token())
                .filter(|t| matches!(t.kind(), TokenKind::Str | TokenKind::StrText))
                .map(|_| l.syntax().text()),
            _ => None,
        };
        let message = text.clone().filter(|_| label.is_none());
        let code = match (arg, &value) {
            (Some(Some(SaidArg::Code)), Some(next::Expr::Name(n))) => n.ident(),
            _ => None,
        };
        let fix = text.filter(|_| d == Decorator::OnDestructure && arg == Some(Some(SaidArg::Fix)));
        if let Some(text) = message.or(fix.clone()) {
            let text = text.as_str();
            let piece = |r: cpl_diag::Span| &text[r.start as usize..r.end as usize];
            let help = string_parts(text).into_iter().map(|p| match p {
                StrPart::Text(r) => piece(r).to_string(),
                StrPart::Expr(r) => {
                    let n = piece(r).split(':').next().unwrap_or("").trim();
                    let ident = n
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_alphabetic() || c == '_')
                        && n.chars().all(|c| c.is_alphanumeric() || c == '_');
                    match ident {
                        true => format!("{{{n}}}"),
                        false => String::new(),
                    }
                }
            });
            match fix {
                Some(_) => out.fix = Some(help.collect()),
                None => out.help = Some(help.collect()),
            }
        } else if let Some(info) = code
            .as_ref()
            .and_then(|c| cpl_diag::registry::lookup(c.text()))
        {
            out.code = Some(info.code);
        } else {
            let span = value.map_or(a.syntax().span(), |v| v.syntax().span());
            errors.push(Msg::at(
                item.at(span),
                Msg::verdict(
                    cpl_diag::codes::UNRESOLVED_NAME,
                    format!(
                        "`@{}` takes a message and `code:` a diagnostic code",
                        d.name()
                    ),
                ),
            ));
        }
    }
    out
}

/// `_..=_` or `_.._` as an impl's type: every range type.
pub(super) fn any_range(t: &super::forms::TyForm) -> bool {
    use cpl_next_syntax::ast as next;
    let super::forms::TyForm::Written(next::Type::Range(r)) = t else {
        return false;
    };
    let Some(next::Expr::Range(re)) = r.expr() else {
        return false;
    };
    let hole = |e: Option<next::Expr>| matches!(e, Some(next::Expr::Hole(_)));
    hole(re.lo()) && hole(re.hi())
}

/// An impl's members are its trait's names: one under the name a member `@was` is E0605, which
/// says the name now (decision 504). An impl's `let` is frozen where the impl is declared, so it
/// reads no `var` (R04.2.26).
pub(super) fn impl_names(
    d: &mut Decls,
    top: &[(ItemId, Form)],
    item: &ItemId,
    tref: &TraitRef,
    form: &super::forms::ImplForm,
) {
    use cpl_next_syntax::ast as next;
    let vars: HashSet<String> = (top.iter())
        .filter_map(|(_, f)| match f {
            Form::Stmt(next::Stmt::Let(l)) => {
                Some(l.patterns().map(|p| (l.is_var(), p)).collect::<Vec<_>>())
            }
            _ => None,
        })
        .flatten()
        .filter_map(|(is_var, p)| match p {
            next::Pattern::Path(p) if p.is_var() || is_var => {
                Some(p.segments().last()?.text().to_string())
            }
            _ => None,
        })
        .collect();
    let code = cpl_diag::codes::BAD_INDEX_IMPL;
    let tname = d.traits[tref.tr].name.clone();
    let members = (form.methods.iter().map(|f| (f.name, f.span, None)))
        .chain(form.lets.iter().map(|l| (l.name, l.span, l.value.as_ref())));
    let members: Vec<_> = members.collect();
    for (n, span, init) in members {
        let n = d.text(n).to_string();
        let now = (d.traits[tref.tr].methods.iter())
            .find(|(_, &tm)| d.f(tm).was.contains(&n))
            .map(|(now, _)| d.text(*now).to_string());
        if let Some(now) = now {
            let msg = format!("`impl {tname}` names this member `{now}`; `{n}` was its old name");
            d.misdeclared.push((item.at(span), code, msg));
        }
        let reads = (init.into_iter())
            .flat_map(|e| e.syntax().descendants().filter_map(next::NameRef::cast));
        for r in reads {
            let Some(v) = r.ident().filter(|v| vars.contains(v.text())) else {
                continue;
            };
            let msg = format!("an impl's `let` is frozen where the impl is declared, and `{}` is a `var`: freeze it first with `let`", v.text());
            d.misdeclared.push((item.at(r.syntax().span()), code, msg));
        }
    }
}

/// A module's items as forms, and the decorators on them no attribute names, by item.
pub(crate) type ReadForms = (
    Vec<(ItemId, Form)>,
    Vec<(ItemId, cpl_next_syntax::ast::Decorator)>,
    Vec<(ItemId, Form)>,
);

/// Each item of `m` as its form, read once; and the decorators on them no attribute names, each
/// with the item it is on, for E0107.
fn read_forms(syms: &mut crate::sym::Syms, m: &crate::modules::Module) -> ReadForms {
    let mut reader = Reader {
        syms,
        unread: Vec::new(),
    };
    let (mut forms, mut unknown, mut locals) = (Vec::new(), Vec::new(), Vec::new());
    for it in m.items.iter() {
        let (form, other) = reader.item(&it.item);
        let (local, local_other) = reader.locals(&it.item);
        unknown.extend((other.into_iter().chain(local_other)).map(|x| (it.id.clone(), x)));
        locals.extend(local.into_iter().map(|(_, f)| (it.id.clone(), f)));
        forms.push((it.id.clone(), form));
    }
    (forms, unknown, locals)
}

/// What a top-level `let` binds, when it binds one name: what `top_values` holds.
fn top_value_of(syms: &mut crate::sym::Syms, item: &ItemId, form: &Form) -> Option<TopValue> {
    use cpl_next_syntax::ast::{Pattern, Stmt};
    let Form::Stmt(Stmt::Let(l)) = form else {
        return None;
    };
    let pats: Vec<Pattern> = l.patterns().collect();
    match pats.as_slice() {
        [Pattern::Path(p)] if p.args().is_none() => {
            let segs: Vec<_> = p.segments().collect();
            match segs.as_slice() {
                [n] => Some(TopValue {
                    name: syms.intern(n.text()),
                    item: item.clone(),
                    mutable: l.is_var() || p.is_var(),
                    within: declared_within(l.ty()),
                }),
                _ => None,
            }
        }
        _ => None,
    }
}

/// The range a top-level value's written type declares, by its literal ends.
fn declared_within(t: Option<cpl_next_syntax::ast::Type>) -> (i64, i64) {
    use cpl_next_syntax::ast::{Expr, Type};
    let all = (i64::MIN + 1, i64::MAX);
    let Some(Expr::Range(r)) = (match t {
        Some(Type::Range(t)) => t.expr(),
        _ => None,
    }) else {
        return all;
    };
    let lo = r
        .lo()
        .map_or(Some(all.0), |e| super::tyconv::literal_int(&e));
    let hi = match r.hi() {
        None => Some(all.1),
        Some(e) => super::tyconv::literal_int(&e).and_then(|k| {
            if r.is_inclusive() {
                Some(k)
            } else {
                k.checked_sub(1)
            }
        }),
    };
    (lo.unwrap_or(all.0), hi.unwrap_or(all.1))
}

/// Whether `f` is a `@memo(word)` fn `word`'s table can key: its word names a `@memo_table`, its
/// parameters and result are written, none `mut`, `self` or variadic, and it has no type
/// parameters, yield or lend (R06.4.1).
fn memo_keyed(
    f: &super::forms::FnForm,
    homes: &HashMap<Sym, (usize, Sym)>,
    syms: &mut crate::sym::Syms,
) -> bool {
    let word = (f.attrs.iter())
        .find(|x| x.attr == crate::attrs::Decorator::Memo)
        .and_then(|x| crate::synth::attr_word(x, syms));
    let plain =
        |p: &super::forms::ParamForm| p.ty.is_some() && !p.mutable && !p.variadic && !p.is_self;
    word.is_some_and(|w| homes.contains_key(&w))
        && !f.params.is_empty()
        && f.params.iter().all(plain)
        && f.ret.is_some()
        && f.generics.is_empty()
        && f.lends.is_none()
        && !f.yields
}

#[cfg(test)]
mod tests {
    /// `lo..hi` reads its struct off the ends' `@role(endpoint)` impl, so std fills the role with
    /// a trait of one associated type and implements it for every domain (decision 456).
    #[test]
    fn std_fills_the_endpoint_role_and_every_domain_has_it() {
        let std = (crate::modules::std_db())
            .and_then(|db| db.get::<crate::modules::StdDecls>(&()))
            .unwrap();
        let d = &std.0.d;
        let tr = d.roles.endpoint.expect("std fills `@role(endpoint)`");
        assert_eq!(d.traits[tr].assoc.len(), 1);
        assert!(d.trait_impls(tr).count() >= 1);
    }
}
