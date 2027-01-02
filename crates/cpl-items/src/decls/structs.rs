//! Pass two of collecting declarations for a struct or a trait, read from its form: its fields'
//! types and set parameters, its default type arguments, its associated types, its supertraits
//! and its methods.
use super::build::{FnOut, ItemOut, SigCx};
use super::forms::{FieldForm, StructForm, TraitForm, TyForm};
use super::tyconv::{self, conv_form, input_bound, trait_ref, TyCx};
use super::*;
use crate::attrs::Decorator;
use cpl_base::ids::ItemId;
use cpl_diag::codes::FIELD_BOUND_FROM_INPUT;
use cpl_diag::msgs::check::FIELD_BOUND_FROM_INPUT_A_FIELD_S_BOUNDS;
use cpl_syntax::ast::AstNode as _;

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
    let doms = d.cx().scope.doms(mid);
    sets_of(item, sd, &d.views[mid.0], &*d, &d.syms, Doms::of(&doms))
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
        drawn: false,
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
    let doms = d.cx().scope.doms(mid);
    let Some((tys, errors)) = defaults_of(item, sd, &d.views[mid.0], &*d, &d.syms, Doms::of(&doms))
    else {
        return;
    };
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
        drawn: false,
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

/// What struct `id`'s body says before its fns: the bounds its methods hold (each owned
/// parameter a `Domain`), the type names it reads, its errors, its fields and its set count.
pub(super) struct StructHeadOut {
    bounds: Vec<(usize, TraitRef)>,
    type_names: TypeNames,
    errors: Vec<Msg>,
    fields: Vec<(Sym, Ty)>,
    n_sets: usize,
}

/// Struct `id`'s fns, each with its name: methods with where each is written, then laws.
pub(super) struct StructFns {
    methods: Vec<(Sym, Span, FnOut)>,
    laws: Vec<(Sym, FnOut)>,
}

/// Struct `id`'s fields, bounds and methods built, each folded into the scope's tables.
pub(super) fn push_struct(d: &mut Decls, mid: ModId, item: &ItemId, id: StructId, sd: &StructForm) {
    let base = d.structs[id].clone();
    let (row, n_sets, errors) = struct_row(d.cx(), (mid, item), sd, base);
    d.structs[id] = row;
    struct_errors(d, id, errors);
    let mut io = d.item_out(item);
    let fns = struct_fns(d.cx(), &mut io, mid, id, sd, n_sets);
    let made = io.into_made();
    d.absorb_item(item, made);
    let methods = d.absorb_struct_fns(item, id, fns);
    let ctor = d.member(&methods, cpl_syntax::grammar::CONSTRUCTOR);
    let sdecl = &mut d.structs[id];
    sdecl.ctor = ctor;
    sdecl.methods = methods;
}

/// A struct's row as its uses read it, before its fns are built (items.md 7(p)): `row` is what
/// the names pass knows of it. With its set parameters' count and its errors.
fn struct_row(
    sc: SigCx,
    (mid, item): (ModId, &ItemId),
    sd: &StructForm,
    mut row: StructDecl,
) -> (StructDecl, usize, Vec<Msg>) {
    let head = struct_head(sc, mid, item, &row, sd);
    let cached = |f: &FieldForm| f.attrs.iter().any(|a| a.attr == Decorator::Cache);
    row.bounds = head.bounds;
    row.type_names = head.type_names;
    row.fields = head.fields;
    row.var_fields = sd.fields.iter().map(|f| f.var).collect();
    row.pub_fields = sd.fields.iter().map(|f| f.public).collect();
    row.cached = sd.fields.iter().map(cached).collect();
    row.spelled = crate::syntax_ref::refs_all(item, super::shapes::spelled_fields(&sd.fields));
    row.defaults = crate::syntax_ref::refs_all(item, sd.fields.iter().map(|f| f.default.clone()));
    row.field_at = (sd.fields.iter())
        .map(|f| {
            let s = ty_at(&f.ty, f.span);
            item.at(Span::new(s.start, s.start))
        })
        .collect();
    row.n_sets = head.n_sets;
    (row, head.n_sets, head.errors)
}

/// The [`StructHeadOut`] of the struct whose row the names pass made `own`, read from its form
/// `sd` in module `mid`.
fn struct_head(
    sc: SigCx,
    mid: ModId,
    item: &ItemId,
    own: &StructDecl,
    sd: &StructForm,
) -> StructHeadOut {
    let doms = sc.scope.doms(mid);
    let view = sc.scope.view(mid);
    let seen = std::cell::RefCell::new(Vec::new());
    let mut cx = TyCx {
        axes: None,
        names: &*view,
        env: sc.tables,
        syms: sc.syms,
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
        drawn: false,
        next_set: Some(0),
        top_ranges: None,
        any_range: None,
        seen: Some(&seen),
    };
    let mut errors = Vec::new();
    let fields = (sd.fields.iter())
        .map(|f| (f.name, field_ty(&mut cx, sc, item, f, &mut errors)))
        .collect();
    // Each method says a bound's errors; the struct keeps the bounds it names.
    let mut bounds: Vec<(usize, TraitRef)> = (sd.bounds.iter())
        .filter_map(|b| {
            let i = sd.generics.iter().position(|g| *g == b.param)?;
            Some((i, trait_ref(&mut cx, &b.tr, &mut Vec::new())?))
        })
        .collect();
    let n_sets = cx.next_set.unwrap_or(0);
    if let Some(domain) = sc.roles.role_trait(Role::Positions) {
        bounds.extend(own.owned.iter().map(|o| {
            let r = TraitRef {
                tr: domain,
                args: Vec::new(),
            };
            (o.0, r)
        }));
    }
    StructHeadOut {
        bounds,
        type_names: seen.take(),
        errors,
        fields,
        n_sets,
    }
}

/// Field `f`'s type, or an error type where its bound names an input value.
fn field_ty(cx: &mut TyCx, sc: SigCx, item: &ItemId, f: &FieldForm, errors: &mut Vec<Msg>) -> Ty {
    let bound = match &f.ty {
        TyForm::Written(t) => input_bound(t, &sc.scope.top_values(), sc.syms),
        _ => None,
    };
    let Some((written, name)) = bound else {
        return conv_form(cx, &super::shapes::unspelled(&f.ty), errors);
    };
    let field = sc.syms.text(f.name).to_string();
    let text = FIELD_BOUND_FROM_INPUT_A_FIELD_S_BOUNDS.say(&[&field, &written, &name]);
    let at = item.at(ty_at(&f.ty, f.span));
    let cause = super::tyconv::items_said(item, errors.len());
    errors.push(Msg::at(at, Msg::verdict(FIELD_BOUND_FROM_INPUT, text)));
    Ty::Error(cause)
}

/// Struct `id`'s methods and laws, its bounds holding in each (`struct Range<D: Domain>`).
fn struct_fns(
    sc: SigCx,
    io: &mut ItemOut,
    mid: ModId,
    id: StructId,
    sd: &StructForm,
    n_sets: usize,
) -> StructFns {
    let self_ty = Ty::Struct(
        id,
        (0..sd.generics.len()).map(Ty::Param).collect(),
        (0..n_sets).map(SetTy::Param).collect(),
    );
    let within = || Within {
        owner: Some(Owner::Struct(id)),
        generics: &sd.generics,
        sets: n_sets,
        self_ty: Some(self_ty.clone()),
        sig: None,
    };
    let mut out = StructFns {
        methods: Vec::new(),
        laws: Vec::new(),
    };
    for m in &sd.methods {
        let mut f = m.clone();
        f.bounds.splice(0..0, sd.bounds.iter().cloned());
        let built = add_fn(sc, io, mid, &f, within());
        out.methods.push((f.name, f.span, built));
    }
    for l in &sd.laws {
        out.laws.push((l.name, add_fn(sc, io, mid, l, within())));
    }
    out
}

impl Decls {
    /// Collect's fold of struct `id`'s fns: each row, a method joined to an earlier one of its
    /// name, each law kept. Its methods by name.
    fn absorb_struct_fns(&mut self, item: &ItemId, id: StructId, fns: StructFns) -> SymMap<FnId> {
        let mut methods = SymMap::default();
        for (name, span, f) in fns.methods {
            let fid = f.id;
            self.absorb_fn(f);
            match methods.get(&name) {
                Some(&first) => _ = self.join_overloads(first, fid, item, span),
                None => _ = methods.insert(name, fid),
            }
        }
        for (name, f) in fns.laws {
            let fid = f.id;
            self.absorb_fn(f);
            self.structs[id].laws.push((name, fid));
        }
        methods
    }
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

/// What trait `id`'s body says before its fns: its parameters, defaults, `where` bounds,
/// associated types' bounds and supertraits as written, and its errors.
pub(super) struct TraitHeadOut {
    tgen: Vec<Sym>,
    defaults: Vec<Option<Ty>>,
    wheres: Vec<(Sym, TraitRef)>,
    assoc_bounds: Vec<(usize, TraitRef)>,
    supers: Vec<TraitRef>,
    errors: Vec<Msg>,
}

/// What a trait's fn is to it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TraitMember {
    Method,
    /// A method whose default is `= self`.
    SelfDefault,
    Law,
}

/// Trait `id`'s defaults, associated types, supertraits and methods built, each folded into
/// the scope's tables.
pub(super) fn push_trait(d: &mut Decls, mid: ModId, item: &ItemId, id: TraitId, t: &TraitForm) {
    let mut io = d.item_out(item);
    let base = d.traits[id].clone();
    let (row, tgen, errors) = trait_row(d.cx(), &mut io, (mid, item, id), t, base);
    let made = io.into_made();
    d.absorb_item(item, made);
    let supers = row.supers.clone();
    d.traits[id] = TraitDecl {
        supers: Vec::new(),
        ..row
    };
    d.module_or_program_errors(mid, errors);
    let mut io = d.item_out(item);
    let fns = trait_fns(d.cx(), &mut io, mid, id, t, &tgen);
    let made = io.into_made();
    d.absorb_item(item, made);
    d.absorb_trait_fns(id, tgen.len(), fns);
    d.traits[id].supers = supers;
}

/// Trait `id`'s row as its uses read it, before its fns are built (items.md 7(p)): `row` is what
/// the names pass knows of it. A bound or supertrait naming the trait itself reads the row
/// built so far, never the scope's. With its parameters and its errors.
fn trait_row(
    sc: SigCx,
    io: &mut ItemOut,
    (mid, item, id): (ModId, &ItemId, TraitId),
    t: &TraitForm,
    mut row: TraitDecl,
) -> (TraitDecl, Vec<Sym>, Vec<Msg>) {
    let TraitHeadOut {
        tgen,
        defaults,
        wheres,
        assoc_bounds,
        supers,
        errors,
    } = trait_head(sc, io, mid, item, t);
    row.defaults = defaults;
    row.wheres = wheres;
    row.assoc = t
        .assoc
        .iter()
        .map(|a| io.syms.text(a.name).to_string())
        .collect();
    let row_of = |tr: TraitId| if tr == id { &row } else { sc.items.t(tr) };
    let assoc_bounds = (assoc_bounds.into_iter())
        .map(|(p, r)| {
            // Defaults fill the bound's parameters; its associated types are the chosen type's.
            let t = row_of(r.tr);
            let n = r.args.len().max(t.input_count());
            let mut r = super::members::with_defaults_from(&t.defaults, r, &Ty::Param(p));
            r.args.truncate(n);
            (p, r)
        })
        .collect();
    let supers = (supers.into_iter())
        .map(|r| super::hidden::super_of(row_of(r.tr), r, t.alias))
        .collect();
    row.assoc_bounds = assoc_bounds;
    row.supers = supers;
    (row, tgen, errors)
}

/// Trait form `t`'s [`TraitHeadOut`] in module `mid`.
fn trait_head(
    sc: SigCx,
    io: &mut ItemOut,
    mid: ModId,
    item: &ItemId,
    t: &TraitForm,
) -> TraitHeadOut {
    let tgen = trait_params(&mut io.syms, t);
    let doms = sc.scope.doms(mid);
    let view = sc.scope.view(mid);
    let mut cx = TyCx {
        axes: None,
        names: &*view,
        env: sc.tables,
        syms: &io.syms,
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
        drawn: false,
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
                let text = io.syms.text(b.written);
                let text = format!("a trait alias's `where` bounds `Self.A`, not `{text}`");
                errors.push(Msg::verdict(cpl_diag::codes::UNKNOWN_TYPE, text));
                return None;
            };
            Some((assoc, trait_ref(&mut cx, &b.tr, &mut errors)?))
        })
        .collect();
    TraitHeadOut {
        tgen,
        defaults,
        wheres,
        assoc_bounds,
        supers,
        errors,
    }
}

/// Trait `id`'s methods then laws, over its parameters `tgen`, each with its name.
fn trait_fns(
    sc: SigCx,
    io: &mut ItemOut,
    mid: ModId,
    id: TraitId,
    t: &TraitForm,
    tgen: &[Sym],
) -> Vec<(Sym, TraitMember, FnOut)> {
    let methods = (t.methods.iter()).map(|m| {
        // `= self` types only where `Self` is the member's type, so it is each such impl's own
        // body, not one the trait checks for every `Self` (decision 714).
        match crate::synth::is_self_value(&m.body) {
            true => (m, TraitMember::SelfDefault),
            false => (m, TraitMember::Method),
        }
    });
    let laws = t.laws.iter().map(|l| (l, TraitMember::Law));
    let mut out = Vec::new();
    for (m, member) in methods.chain(laws) {
        let within = Within {
            owner: Some(Owner::Trait(id)),
            generics: tgen,
            sets: 0,
            self_ty: Some(Ty::Param(0)),
            sig: None,
        };
        out.push((m.name, member, add_fn(sc, io, mid, m, within)));
    }
    out
}

impl Decls {
    /// Collect's fold of trait `id`'s fns, of its `n_params` parameters: each row, bounded by
    /// the trait, a `= self` default's body left to each impl.
    fn absorb_trait_fns(
        &mut self,
        id: TraitId,
        n_params: usize,
        fns: Vec<(Sym, TraitMember, FnOut)>,
    ) {
        // Inside the trait, `Self` has the trait: a default body may call its other fns.
        let own = TraitRef {
            tr: id,
            args: (1..n_params).map(Ty::Param).collect(),
        };
        let mut methods = SymMap::default();
        for (name, member, f) in fns {
            let fid = f.id;
            self.absorb_fn(f);
            if member == TraitMember::SelfDefault {
                self.fns[fid].body = Body::None;
                self.traits[id].self_defaults.push(name);
            }
            self.fns[fid].bounds.push((0, own.clone()));
            match member {
                TraitMember::Law => self.traits[id].laws.push((name, fid)),
                TraitMember::Method | TraitMember::SelfDefault => _ = methods.insert(name, fid),
            }
        }
        self.traits[id].methods = methods;
    }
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
