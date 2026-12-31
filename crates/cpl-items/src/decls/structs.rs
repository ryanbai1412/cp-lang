//! Pass two of collecting declarations for a struct or a trait, read from its form: its fields'
//! types and set parameters, its default type arguments, its associated types, its supertraits
//! and its methods.
use super::forms::{FieldForm, StructForm, TraitForm, TyForm};
use super::tyconv::{self, conv_form, input_bound, trait_ref, TyCx};
use super::*;
use crate::attrs::Decorator;
use cpl_base::ids::ItemId;
use cpl_diag::codes::FIELD_BOUND_FROM_INPUT;
use cpl_diag::msgs::check::FIELD_BOUND_FROM_INPUT_A_FIELD_S_BOUNDS;
use cpl_syntax::ast::AstNode as _;

/// The domains module `m`'s types may name, by name.
pub(super) fn doms(d: &mut Decls, m: ModId) -> HashMap<Sym, Ty> {
    d.doms_in(m)
}

/// Where type `t` is written, or `at` for one the compiler made.
fn ty_at(t: &TyForm, at: Span) -> Span {
    match t {
        TyForm::Written(t) => t.syntax().span(),
        _ => at,
    }
}

/// How many set parameters struct `sd`'s fields take, as far as the structs it holds are known:
/// one per field of fn type, and those of each struct a field holds.
pub(super) fn struct_sets(d: &mut Decls, (mid, item): (ModId, &ItemId), sd: &StructForm) -> usize {
    let doms = doms(d, mid);
    let view = d.views[mid.0].clone();
    let tables = d.tables();
    sets_of(item, sd, &view, &tables, &tables.syms, Doms::of(&doms))
}

/// How many set parameters struct `sd`'s fields take, its names read in `names` and other
/// structs' through `env` alone, so `struct_sets(s)` can answer it as a query (items.md 7a (l)).
pub fn sets_of(
    item: &ItemId,
    sd: &StructForm,
    names: &View,
    env: &dyn crate::views::TypeTables,
    syms: &dyn crate::sym::SymLookup,
    doms: Doms<'_>,
) -> usize {
    let mut cx = TyCx {
        axes: None,
        names,
        env,
        syms,
        item: item.clone(),
        generics: &sd.generics,
        outer: &sd.generics,
        args: None,
        expanding: Vec::new(),
        doms,
        scoped: &tyconv::unscoped,
        self_ty: None,
        self_name: None,
        rows: None,
        ret_slots: None,
        next_set: Some(0),
        top_ranges: None,
        any_range: None,
        seen: None,
    };
    let mut errors = Vec::new();
    for f in &sd.fields {
        conv_form(&mut cx, &f.ty, &mut errors);
    }
    cx.next_set.unwrap_or(0)
}

/// Struct `id`'s default type arguments, which name its earlier parameters and any struct.
pub(super) fn struct_defaults(
    d: &mut Decls,
    (mid, item): (ModId, &ItemId),
    id: StructId,
    sd: &StructForm,
) {
    let doms = doms(d, mid);
    let view = d.views[mid.0].clone();
    let tables = d.tables();
    let Some((tys, errors)) = defaults_of(item, sd, &view, &tables, &tables.syms, Doms::of(&doms))
    else {
        return;
    };
    drop(tables);
    Arc::make_mut(&mut d.struct_defaults).insert(id, tys);
    struct_errors(d, id, errors);
}

/// Struct `sd`'s default type arguments and what converting them said, or `None` when it
/// declares none; read through `names` and `env` alone, so `struct_defaults(s)` can be a query.
pub fn defaults_of(
    item: &ItemId,
    sd: &StructForm,
    names: &View,
    env: &dyn crate::views::TypeTables,
    syms: &dyn crate::sym::SymLookup,
    doms: Doms<'_>,
) -> Option<(Vec<Option<Ty>>, Vec<Msg>)> {
    if sd.generic_defaults.iter().all(Option::is_none) {
        return None;
    }
    let mut cx = TyCx {
        axes: None,
        names,
        env,
        syms,
        item: item.clone(),
        generics: &sd.generics,
        outer: &sd.generics,
        args: None,
        expanding: Vec::new(),
        doms,
        scoped: &tyconv::unscoped,
        self_ty: None,
        self_name: None,
        rows: None,
        ret_slots: None,
        next_set: None,
        top_ranges: None,
        any_range: None,
        seen: None,
    };
    let mut errors = Vec::new();
    let tys = (sd.generic_defaults.iter())
        .map(|t| t.as_ref().map(|t| conv_form(&mut cx, t, &mut errors)))
        .collect();
    Some((tys, errors))
}

/// Struct `id`'s fields, bounds and methods.
pub(super) fn struct_body(d: &mut Decls, mid: ModId, item: &ItemId, id: StructId, sd: &StructForm) {
    let doms = doms(d, mid);
    let view = d.views[mid.0].clone();
    let tables = d.tables();
    let seen = std::cell::RefCell::new(Vec::new());
    let mut cx = TyCx {
        axes: None,
        names: &*view,
        env: &tables,
        syms: &tables.syms,
        item: item.clone(),
        generics: &sd.generics,
        outer: &sd.generics,
        args: None,
        expanding: Vec::new(),
        doms: super::tyconv::Doms::of(&doms),
        scoped: &tyconv::unscoped,
        self_ty: None,
        self_name: None,
        rows: None,
        ret_slots: None,
        next_set: Some(0),
        top_ranges: None,
        any_range: None,
        seen: Some(&seen),
    };
    let mut errors = Vec::new();
    let mut fields: Vec<(Sym, Ty)> = Vec::new();
    for f in &sd.fields {
        let bound = match &f.ty {
            TyForm::Written(t) => input_bound(t, &tables.values, &tables.syms),
            _ => None,
        };
        let ty = match bound {
            Some((written, name)) => {
                let field = tables.syms.text(f.name).to_string();
                let text = FIELD_BOUND_FROM_INPUT_A_FIELD_S_BOUNDS.say(&[&field, &written, &name]);
                let at = item.at(ty_at(&f.ty, f.span));
                let cause = super::tyconv::items_said(item, errors.len());
                errors.push(Msg::at(at, Msg::verdict(FIELD_BOUND_FROM_INPUT, text)));
                Ty::Error(cause)
            }
            None => conv_form(&mut cx, &super::shapes::unspelled(&f.ty), &mut errors),
        };
        fields.push((f.name, ty));
    }
    // Each method says a bound's errors; the struct keeps the bounds it names.
    let bounds: Vec<(usize, TraitRef)> = (sd.bounds.iter())
        .filter_map(|b| {
            let i = sd.generics.iter().position(|g| *g == b.param)?;
            Some((i, trait_ref(&mut cx, &b.tr, &mut Vec::new())?))
        })
        .collect();
    let n_sets = cx.next_set.unwrap_or(0);
    // Its tables share `d`'s rows; dropped first, the writes below copy none of them.
    drop(cx);
    drop(tables);
    d.structs[id].bounds = bounds;
    d.structs[id].type_names = seen.take();
    struct_errors(d, id, errors);
    if let Some(domain) = d.roles.domain {
        let owned: Vec<usize> = d.structs[id].owned.iter().map(|o| o.0).collect();
        d.structs[id].bounds.extend(owned.into_iter().map(|k| {
            let r = TraitRef {
                tr: domain,
                args: Vec::new(),
            };
            (k, r)
        }));
    }
    let self_ty = Ty::Struct(
        id,
        (0..sd.generics.len()).map(Ty::Param).collect(),
        (0..n_sets).map(SetTy::Param).collect(),
    );
    let mut methods = crate::sym::SymMap::default();
    for m in &sd.methods {
        // The struct's bounds hold in each of its methods (`struct Range<D: Domain>`).
        let mut f = m.clone();
        f.bounds.splice(0..0, sd.bounds.iter().cloned());
        let within = Within {
            owner: Some(Owner::Struct(id)),
            generics: &sd.generics,
            sets: n_sets,
            self_ty: Some(self_ty.clone()),
            sig: None,
        };
        let fid = add_fn(d, mid, item.clone(), &f, within);
        match methods.get(&f.name) {
            Some(&first) => _ = d.join_overloads(first, fid, item, f.span),
            None => _ = methods.insert(f.name, fid),
        }
    }
    for l in &sd.laws {
        let within = Within {
            owner: Some(Owner::Struct(id)),
            generics: &sd.generics,
            sets: n_sets,
            self_ty: Some(self_ty.clone()),
            sig: None,
        };
        let fid = add_fn(d, mid, item.clone(), l, within);
        d.structs[id].laws.push((l.name, fid));
    }
    let ctor = d.member(&methods, cpl_syntax::grammar::CONSTRUCTOR);
    let cached = |f: &FieldForm| f.attrs.iter().any(|a| a.attr == Decorator::Cache);
    let sdecl = &mut d.structs[id];
    sdecl.fields = fields;
    sdecl.var_fields = sd.fields.iter().map(|f| f.var).collect();
    sdecl.pub_fields = sd.fields.iter().map(|f| f.public).collect();
    sdecl.cached = sd.fields.iter().map(cached).collect();
    sdecl.spelled = crate::syntax_ref::refs_all(item, super::shapes::spelled_fields(&sd.fields));
    sdecl.defaults = crate::syntax_ref::refs_all(item, sd.fields.iter().map(|f| f.default.clone()));
    sdecl.field_at = (sd.fields.iter())
        .map(|f| {
            let s = ty_at(&f.ty, f.span);
            item.at(Span::new(s.start, s.start))
        })
        .collect();
    sdecl.n_sets = n_sets;
    sdecl.ctor = ctor;
    sdecl.methods = methods;
}

/// A trait's parameters: `Self`, its own, then `Self.A` for each associated type `A`.
fn trait_params(s: &mut crate::sym::Added, t: &TraitForm) -> Vec<Sym> {
    let mut tgen = vec![s.intern("Self")];
    tgen.extend(t.generics.iter().copied());
    for a in &t.assoc {
        let n = format!("Self.{}", s.text(a.name));
        tgen.push(s.intern(&n));
    }
    tgen
}

/// Trait `id`'s defaults, associated types, supertraits and methods.
pub(super) fn trait_body(d: &mut Decls, mid: ModId, item: &ItemId, id: TraitId, t: &TraitForm) {
    let tgen = d.with_added(|_, s| trait_params(s, t));
    let doms = doms(d, mid);
    let view = d.views[mid.0].clone();
    let tables = d.tables();
    let mut cx = TyCx {
        axes: None,
        names: &*view,
        env: &tables,
        syms: &tables.syms,
        item: item.clone(),
        generics: &tgen,
        outer: &tgen,
        args: None,
        expanding: Vec::new(),
        doms: super::tyconv::Doms::of(&doms),
        scoped: &tyconv::unscoped,
        self_ty: Some(Ty::Param(0)),
        self_name: None,
        rows: None,
        ret_slots: None,
        next_set: None,
        top_ranges: None,
        any_range: None,
        seen: None,
    };
    let mut errors = Vec::new();
    let mut defaults: Vec<Option<Ty>> = (t.generic_defaults.iter())
        .map(|g| g.as_ref().map(|g| conv_form(&mut cx, g, &mut errors)))
        .collect();
    // `type Taken = Slice<Self>`: what an impl that leaves it out has.
    for a in &t.assoc {
        defaults.push(
            a.default
                .as_ref()
                .map(|g| conv_form(&mut cx, g, &mut errors)),
        );
    }
    let first = tgen.len() - t.assoc.len();
    let mut assoc_bounds = Vec::new();
    for (k, a) in t.assoc.iter().enumerate() {
        for b in &a.bounds {
            if let Some(r) = trait_ref(&mut cx, b, &mut errors) {
                assoc_bounds.push((first + k, r));
            }
        }
    }
    let supers: Vec<TraitRef> = (t.supers.iter())
        .filter_map(|s| trait_ref(&mut cx, s, &mut errors))
        .collect();
    let wheres: Vec<(Sym, TraitRef)> = (t.wheres.iter())
        .filter_map(|b| {
            let Some(assoc) = b.assoc else {
                let text = tables.syms.text(b.written);
                let text = format!("a trait alias's `where` bounds `Self.A`, not `{text}`");
                errors.push(Msg::verdict(cpl_diag::codes::UNKNOWN_TYPE, text));
                return None;
            };
            Some((assoc, trait_ref(&mut cx, &b.tr, &mut errors)?))
        })
        .collect();
    d.traits[id].defaults = defaults;
    d.traits[id].wheres = wheres;
    let assoc_bounds = (assoc_bounds.into_iter())
        .map(|(p, r)| {
            // Defaults fill the bound's parameters; its associated types are the chosen type's.
            let t = &d.traits[r.tr];
            let n = r.args.len().max(t.defaults.len() - t.assoc.len());
            let mut r = d.with_defaults(r, &Ty::Param(p));
            r.args.truncate(n);
            (p, r)
        })
        .collect();
    let supers = (supers.into_iter())
        .map(|r| super::hidden::super_of_trait(d.cx(), r, t.alias))
        .collect();
    d.traits[id].assoc = t.assoc.iter().map(|a| d.text(a.name).to_string()).collect();
    d.traits[id].assoc_bounds = assoc_bounds;
    d.module_or_program_errors(mid, errors);
    let mut methods = crate::sym::SymMap::default();
    let laws = t.laws.iter().map(|l| (l, true));
    for (m, laws) in t.methods.iter().map(|m| (m, false)).chain(laws) {
        let within = Within {
            owner: Some(Owner::Trait(id)),
            generics: &tgen,
            sets: 0,
            self_ty: Some(Ty::Param(0)),
            sig: None,
        };
        let fid = add_fn(d, mid, item.clone(), m, within);
        // `= self` types only where `Self` is the member's type, so it is each such impl's own
        // body, not one the trait checks for every `Self` (decision 714).
        if !laws && crate::synth::is_self_value(&m.body) {
            d.fns[fid].body = Body::None;
            d.traits[id].self_defaults.push(m.name);
        }
        // Inside the trait, `Self` has the trait: a default body may call its other fns.
        let own = TraitRef {
            tr: id,
            args: (1..tgen.len()).map(Ty::Param).collect(),
        };
        d.fns[fid].bounds.push((0, own));
        match laws {
            true => d.traits[id].laws.push((m.name, fid)),
            false => _ = methods.insert(m.name, fid),
        }
    }
    d.traits[id].methods = methods;
    d.traits[id].supers = supers;
}

/// Struct `s`'s parameters that are each value's own domain, with their names.
pub fn owned_params(s: &StructDecl) -> Vec<(usize, String, Ty)> {
    (s.owned.iter())
        .map(|(k, c, _)| (*k, s.generics[*k].clone(), c.clone()))
        .collect()
}

/// `errors` as `id`'s; a struct with none has no entry.
fn struct_errors(d: &mut Decls, id: StructId, errors: Vec<Msg>) {
    if !errors.is_empty() {
        d.item_errors.structs.entry(id).or_default().extend(errors);
    }
}

impl FnDecl {
    /// The struct whose `@cache` fields this read-only method may write: a by-value method's
    /// owner (R05.10.10).
    pub fn cache_owner(&self) -> Option<StructId> {
        let Some(Owner::Struct(s)) = &self.owner else {
            return None;
        };
        (self.self_mode == SelfMode::Value).then_some(*s)
    }
}

impl Decls {
    /// A read-only method that may still write its receiver's `@cache` fields, so a call
    /// lends the receiver for writing (R05.10.10).
    pub fn writes_cache(&self, f: FnId) -> bool {
        (self.f(f).cache_owner()).is_some_and(|s| self.s(s).cached.contains(&true))
    }
}
