//! Pass two for a trait impl, read from its form: its parameters, header, associated types,
//! bounds and methods, checked against the impls already made (R08.1).
use super::build::SigCx;
use super::forms::{FnForm, Form, ImplForm, TyForm};
use super::range_impl::{at_every_range, range_params};
use super::tyconv::{self, conv_form, trait_ref, TyCx};
use super::Impls;
use super::*;
use crate::sym::Added;
use cpl_base::ids::ItemId;

/// The trait's signature for an impl's fn, in the impl's terms: what an untyped parameter or a
/// missing result means (R08.1.2).
pub(super) struct TraitSig {
    pub(super) self_mode: SelfMode,
    pub(super) params: Vec<Ty>,
    pub(super) ret: Ty,
    /// The trait fn's own set parameters, the impl's fn's after the impl's.
    pub(super) sets: usize,
    /// The trait fn's result slots, which `ret` names.
    pub(super) ret_sets: usize,
    /// What the trait fn's result lends, which an impl's fn writing no result keeps.
    pub(super) lends: Option<Vec<usize>>,
}

/// What became of an impl: made, refused or reported, or waiting on its fields' impls.
pub(super) enum Made {
    Done,
    Wait,
}

/// What a made impl asks of its struct's parameters.
#[derive(Clone, Copy)]
pub(super) enum Asks {
    /// What each field's type takes the impl's trait by, its `@cache` fields too when it
    /// copies them (R08.1.6).
    Fields { caches: bool },
    /// Only its written bounds: a `without` form's impl reads the record's field names, not
    /// their types (R08.4.1).
    Written,
}

/// A trait impl to make, and where.
pub(super) struct Of<'a> {
    pub mid: ModId,
    pub item: &'a ItemId,
    pub form: &'a ImplForm,
    pub tr: &'a TyForm,
    /// The struct a derived impl is made for.
    pub derived_for: Option<Named>,
    /// What a made impl asks of its struct's parameters.
    pub asks: Asks,
    /// The first impl this layer makes: those before are std's.
    pub impls_from: usize,
    /// The module's written forms, which an impl's `let` may not read a `var` of.
    pub top: &'a [(ItemId, Form)],
}

/// The impl's own type parameters: those it declares, then what its header and bounds write
/// that names nothing (`K` of `impl<S: Indexed<K, T>, K, T>`), then the domain each value of
/// its type owns (`impl Indexed<Idx, T> for Rebased<S>`).
fn impl_generics(
    cx: SigCx,
    s: &mut Added,
    view: &View,
    named: &dyn Fn(Sym) -> bool,
    form: &ImplForm,
    tr: &TyForm,
) -> Vec<Sym> {
    let mut generics: Vec<Sym> = form.generics.clone();
    let written = [tr, &form.self_ty]
        .into_iter()
        .chain(form.bounds.iter().map(|b| &b.tr));
    for t in written {
        if let TyForm::Written(t) = t {
            unnamed(t, named, s, &mut generics);
        }
    }
    let TyForm::Written(cpl_syntax::ast::Type::Path(p)) = &form.self_ty else {
        return generics;
    };
    let head = s.intern(&tyconv::path_text(p));
    if let Some(Named::Struct(st)) = view.get(&head).copied() {
        let owned: Vec<String> = (super::owned_params(cx.items.s(st)).into_iter())
            .map(|(_, n, _)| n.to_string())
            .collect();
        for n in owned {
            let n = s.intern(&n);
            if !generics.contains(&n) {
                generics.push(n);
            }
        }
    }
    generics
}

pub(super) fn trait_impl(d: &mut Decls, of: Of) -> Made {
    let Of {
        mid,
        item,
        form,
        tr,
        derived_for: id,
        asks,
        impls_from,
        top,
    } = of;
    let view = d.views[mid.0].clone();
    let names = |n: Sym| view.get(&n).copied();
    let home = form.trait_home.map(|m| d.views[m.0].clone());
    let home_names = |n: Sym| home.as_ref().and_then(|v| v.get(&n).copied());
    let named = d.type_names(mid);
    let mut generics = d.with_added(|cx, s| impl_generics(cx, s, &view, &named, form, tr));
    let mut heads: Vec<(Sym, usize, TraitId, usize)> = Vec::new();
    for b in &form.bounds {
        if let Some((n, k)) = bound_trait(&d.syms, &b.tr) {
            if let Some(Named::Trait(t)) = names(n) {
                super::bounds::push_heads(d.cx(), &mut heads, b.param, t, k);
            }
        }
    }
    let hidden = d.with_added(|d, s| hidden_params(d, s, &heads, &mut generics));
    let Some((range_param, arg_range)) = range_params(d, form, tr, item, &mut generics) else {
        return Made::Done;
    };
    let doms = super::structs::doms(d, mid);
    let tables = d.tables();
    let mut errors = Vec::new();
    let seen = std::cell::RefCell::new(Vec::new());
    let mut cx = TyCx {
        axes: None,
        names: &*view,
        env: &tables,
        syms: &tables.syms,
        item: item.clone(),
        generics: &generics,
        outer: &generics,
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
    let for_ =
        range_param.map_or_else(|| conv_form(&mut cx, &form.self_ty, &mut errors), Ty::Param);
    cx.self_ty = Some(for_.clone());
    let head = range_param.map_or_else(|| for_.clone(), Ty::AnyRange);
    cx.any_range = arg_range;
    let tref = match home.is_some() {
        true => home_trait_ref(&mut cx, &home_names, tr, &mut errors),
        false => trait_ref(&mut cx, tr, &mut errors),
    };
    cx.any_range = None;
    let tref = tref.map(|r| d.with_defaults(r, &for_));
    let start = item.at(Span::new(form.span.start, form.span.start));
    // An associated type is the argument the impl's body writes: `type Arc = A`.
    let mut assoc_at = Vec::new();
    let mut missing = Vec::new();
    let mut placed = Vec::new();
    // Each defaulted associated type the impl writes, as the trait's parameter it is.
    let mut overridden: Vec<(usize, String, SourceId)> = Vec::new();
    let tref = tref.map(|mut r| {
        let assoc = d.traits[r.tr].assoc.clone();
        let n = d.traits[r.tr].defaults.len() - assoc.len();
        if r.args.len() >= n {
            r.args.truncate(n);
            for (k, a) in assoc.iter().enumerate() {
                let written = form.assoc.iter().find(|(name, ..)| d.text(*name) == a);
                assoc_at.push(written.map_or(start.clone(), |(_, sp, _)| {
                    item.at(Span::new(sp.start, sp.start))
                }));
                let default = d.traits[r.tr].defaults[n + k].clone();
                match (written, default) {
                    (Some((.., t)), default) => {
                        if let (Some((_, sp, _)), Some(_)) = (written, default) {
                            let at = item.at(Span::new(sp.start, sp.start));
                            overridden.push((n + k + 1, a.clone(), at));
                        }
                        r.args.push(conv_form(&mut cx, t, &mut errors));
                    }
                    (None, Some(t)) => {
                        let mut tys = vec![for_.clone()];
                        tys.extend(r.args.iter().cloned());
                        r.args.push(
                            Subst {
                                tys: &tys,
                                sets: &[],
                            }
                            .ty(&t),
                        );
                    }
                    (None, None) => {
                        let tname = &d.traits[r.tr].name;
                        let k = (d.misdeclared.iter().filter(|m| m.0.item == *item).count())
                            + missing.len();
                        missing.push(format!(
                            "`impl {tname}` does not say its associated type `{a}` (R08.1.9)"
                        ));
                        r.args.push(Ty::Error(tyconv::decls_said(item, k)));
                    }
                }
            }
        }
        r
    });
    let (mut ibounds, implied, ifields) =
        super::bounds::impl_bounds(d, &mut cx, form, &generics, &hidden, &mut errors);
    // A range type is a domain with an order (R04.2.31), so `Self` in a `_..=_` impl's fns
    // meets `Domain` and `Ordered`; the impl itself is not bound by them.
    let mut fn_bounds = ibounds.clone();
    for i in range_param.into_iter().chain(arg_range) {
        for tr in [d.roles.domain, d.roles.order].into_iter().flatten() {
            let r = TraitRef {
                tr,
                args: Vec::new(),
            };
            fn_bounds.push((i, r));
        }
    }
    // An impl is only ever of a type its struct admits, so its fns assume the struct's bounds
    // on the parameters its head passes on, as the struct's own methods do, unless the impl
    // bounds that parameter by the trait itself (R08.1.13).
    if let Ty::Struct(s, args, sets) = &for_ {
        let sub = Subst { tys: args, sets };
        for (j, r) in &d.structs[*s].bounds {
            if let Some(Ty::Param(i)) = args.get(*j) {
                let args = r.args.iter().map(|t| sub.ty(t)).collect();
                if !fn_bounds.iter().any(|(p, t)| p == i && t.tr == r.tr) {
                    fn_bounds.push((*i, TraitRef { tr: r.tr, args }));
                }
            }
        }
    }
    let n_sets = cx.next_set.unwrap_or(0);
    // An impl the slice cannot build is said where a program reaches it: through its type when
    // that is a struct, else through its trait.
    if let (Some(r), false) = (&tref, errors.is_empty()) {
        match &for_ {
            Ty::Struct(sd, ..) => d
                .item_errors
                .structs
                .entry(*sd)
                .or_default()
                .append(&mut errors),
            _ => d
                .item_errors
                .traits
                .entry(r.tr)
                .or_default()
                .append(&mut errors),
        }
        return Made::Done;
    }
    let broken = tref.is_none() && id.is_none();
    let Some(tref) = tref.filter(|_| errors.is_empty()) else {
        if errors.is_empty() {
            errors.push(Msg::verdict(
                cpl_diag::codes::UNKNOWN_TYPE,
                "impl of an unknown trait",
            ));
        }
        d.module_or_program_errors(mid, errors);
        if broken {
            keep_broken(d, mid, item, &for_, form);
        }
        return Made::Done;
    };
    let fields = match asks {
        Asks::Fields { caches } => Some(caches),
        Asks::Written => None,
    };
    let derives = id.filter(|_| !d.field_trait(tref.tr)).zip(fields);
    if let Some((Named::Struct(sid), caches)) = derives {
        let memo = super::ImplMemo::default();
        let impls = Impls {
            memo: Some(&memo),
            ..Impls::of(d)
        };
        let Some(asked) = impls.derived_bounds(sid, &tref, caches) else {
            return Made::Wait;
        };
        for b in asked {
            if !ibounds.contains(&b) {
                fn_bounds.push(b.clone());
                ibounds.push(b);
            }
        }
    }
    let at = start;
    let tname = d.traits[tref.tr].name.clone();
    super::collect::impl_names(d, top, item, &tref, form);
    // An impl for every record with some fields is not a blanket one: a record takes it over a
    // blanket impl it also meets (R08.4.5).
    let rank = d.rank_of(&head, &ibounds);
    let head_ref = at_every_range(d, &tref, arg_range);
    // Two impls whose heads meet are apart where a bound of one never holds: no impl this
    // module sees, its own and those of the modules it reads, gives it there (R08.1.2).
    let clashes = |d: &Decls, im: &ImplDecl| {
        (d.meets(im, rank, &head_ref, &head, &ibounds))
            .is_some_and(|bs| d.never_held(bs).is_empty())
    };
    // A transparent alias is the type it names everywhere, so an impl for it would be one for
    // every value of that type (R02.6.2).
    let alias = match &form.self_ty {
        TyForm::Named(n, _) => Some(*n),
        TyForm::Written(cpl_syntax::ast::Type::Path(p)) => d.syms.get(&tyconv::path_text(p)),
        _ => None,
    };
    if let Some(n) = alias.filter(|n| matches!(names(*n), Some(Named::Alias(_)))) {
        let a = d.text(n);
        d.misdeclared.push((
            at,
            cpl_diag::codes::UNSUPPORTED,
            format!(
                "`{a}` is a type alias, the type it names everywhere: declare `struct {a}` \
                 to give it an impl of its own (R02.6.2)"
            ),
        ));
        return Made::Done;
    }
    // Every written impl is made before any derived one, so it meets none.
    let written = id.is_none();
    let mut absent = Vec::new();
    let mut clash = false;
    for im in (d.impls.iter()).filter(|im| d.live(im) && !(written && im.derived)) {
        let Some(bs) = d.meets(im, rank, &head_ref, &head, &ibounds) else {
            continue;
        };
        let apart = d.never_held(bs);
        clash = apart.is_empty();
        if clash {
            break;
        }
        absent.push(Absent {
            never: apart,
            of: tref.tr,
        });
    }
    if clash {
        // A type's own impl replaces its derived one (R08.1.6).
        if id.is_none() {
            d.misdeclared.push((
                at,
                cpl_diag::codes::DUPLICATE_DEFINITION,
                format!("a second impl of `{tname}` for one type (R08.1.2)"),
            ));
        }
        return Made::Done;
    }
    // An impl that gives the last bound keeping two impls apart makes them meet: the clash is
    // this impl's, wherever the two are declared (R08.1.2).
    let given: Vec<Vec<bool>> = (d.absent.iter())
        .map(|a| {
            (a.never.iter())
                .map(|(tr, t)| *tr == tref.tr && d.gives(&head, &ibounds, t, 4))
                .collect()
        })
        .collect();
    let met =
        (d.absent.iter().zip(&given)).find(|(a, g)| !a.never.is_empty() && g.iter().all(|&x| x));
    if let Some((a, _)) = met {
        let of = &d.traits[a.of].name;
        d.misdeclared.push((
            at,
            cpl_diag::codes::DUPLICATE_DEFINITION,
            format!(
                "this impl of `{tname}` gives the last bound that kept two impls of `{of}` \
                 apart, so they meet (R08.1.2)"
            ),
        ));
        return Made::Done;
    }
    if d.traits[tref.tr].alias {
        d.misdeclared.push((
            at,
            cpl_diag::codes::UNSUPPORTED,
            format!("`{tname}` is a trait alias: impl each trait it names (R08.2.6)"),
        ));
        return Made::Done;
    }
    // An impl lives with its trait, its type or a type among the trait's arguments
    // (`impl Into<E> for Int`), or with its fn for `type_of(f)` (R08.1.11), so it is never an
    // orphan (R08.5.2).
    let local = |t: &Ty| match t {
        Ty::Struct(sd, ..) => d.s(*sd).module == mid,
        Ty::Clo(c) => matches!(&**c, CloRef::Item(f) if d.f(f.decl).module == mid),
        _ => false,
    };
    if d.traits[tref.tr].module != mid && !local(&for_) && !tref.args.iter().any(local) {
        d.misdeclared.push((
            at,
            cpl_diag::codes::UNSUPPORTED,
            format!(
                "`{tname}` and the type are both declared elsewhere: an impl lives with one of them"
            ),
        ));
        return Made::Done;
    }
    // ... and replaces one std derived (R08.1.6).
    let before: Vec<ImplId> = d.impls.ids().take(impls_from).collect();
    for k in before.into_iter().filter(|_| written) {
        if d.impls[k].derived && d.live(&d.impls[k]) && clashes(d, &d.impls[k]) {
            d.impls[k].replaced = true;
        }
    }
    for (a, g) in d.absent.iter_mut().zip(given) {
        let mut g = g.into_iter();
        a.never.retain(|_| !g.next().unwrap_or(false));
    }
    d.absent.extend(absent);
    let derived = id.is_some();
    let id = d.impls.next_id(&at.item);
    if !derived && !form.derived {
        not_members(d, (mid, item), form, tref.tr, &for_);
    }
    // An impl's `let count = e` is the getter `count` (R04.2.26), and a bodiless `@get` member
    // the impl leaves out is met by the field of that name (R12.11.3).
    let mut filled: Vec<FnForm> = form
        .lets
        .iter()
        .filter_map(crate::synth::value_fn)
        .collect();
    if let Ty::Struct(sid, ..) = &for_ {
        let mut ms: Vec<(Sym, FnId)> = (d.traits[tref.tr].methods.iter())
            .map(|(&n, &f)| (n, f))
            .collect();
        ms.sort_by_key(|&(n, _)| d.text(n).to_string());
        let has = |n: Sym| form.methods.iter().chain(&filled).any(|m| m.name == n);
        let getters: Vec<Sym> = (ms.into_iter())
            .filter(|&(n, tm)| {
                let tf = d.f(tm);
                tf.getter
                    && matches!(tf.body, Body::None)
                    && !has(n)
                    && d.field(*sid, d.text(n)).is_some()
            })
            .map(|(n, _)| n)
            .collect();
        for n in getters {
            filled.push(crate::synth::field_getter(n, form.span, &mut d.syms));
        }
    }
    if !derived && !form.derived {
        required(
            (&d.traits, &d.fns, &mut d.syms),
            form,
            &tref,
            (&for_, generics.len(), &overridden),
            &mut filled,
            (&mut missing, &mut placed),
        );
    }
    let mut methods = crate::sym::SymMap::default();
    for m in form.methods.iter().chain(&filled) {
        let sig = d.traits[tref.tr].methods.get(&m.name).map(|&tm| {
            let td = d.f(tm);
            let tys = in_impl_terms(td, &for_, &tref.args, generics.len());
            let sets: Vec<SetTy> = (0..td.n_sets).map(|j| SetTy::Param(n_sets + j)).collect();
            let sub = Subst {
                tys: &tys,
                sets: &sets,
            };
            TraitSig {
                sets: td.n_sets,
                self_mode: td.self_mode,
                params: td.params.iter().map(|p| sub.ty(&p.ty)).collect(),
                ret: sub.ty(&td.ret),
                ret_sets: td.n_ret_sets,
                lends: td.lends.clone(),
            }
        });
        let within = Within {
            owner: Some(Owner::Impl(id)),
            generics: &generics,
            sets: n_sets,
            self_ty: Some(for_.clone()),
            sig,
        };
        let fid = add_fn(d, mid, item.clone(), m, within);
        // The impl's parameters come first in each method's, with its bounds.
        d.fns[fid].bounds.extend(fn_bounds.iter().cloned());
        d.fns[fid].implied.extend(implied.iter().cloned());
        d.fns[fid].field_bounds.extend(ifields.iter().cloned());
        methods.insert(m.name, fid);
    }
    let code = cpl_diag::codes::MISSING_IMPL;
    (d.misdeclared).extend(missing.into_iter().map(|m| (at.clone(), code, m)));
    (d.misdeclared).extend(placed.into_iter().map(|(at, m)| (at, code, m)));
    let generics = generics.iter().map(|g| d.text(*g).to_string()).collect();
    d.item_type_names.push((mid, item.clone(), seen.take()));
    d.push_impl(ImplDecl {
        trait_: head_ref,
        generics,
        bounds: ibounds,
        field_bounds: ifields,
        for_: head,
        methods,
        at,
        assoc_at,
        module: mid,
        derived,
        replaced: false,
    });
    Made::Done
}

/// An impl of a trait that names none keeps its fns as its struct's, so a call on that head
/// stays typed and the slip is said once (items.md `Broken`).
fn keep_broken(d: &mut Decls, mid: ModId, item: &ItemId, for_: &Ty, form: &ImplForm) {
    if let Ty::Struct(s, ..) = for_ {
        if d.s(*s).module == mid {
            d.structs[*s].broken.get_or_insert_with(|| item.clone());
            super::inherent::inherent_impl(d, mid, item.clone(), *s, form);
        }
    }
}

/// What each of trait fn `td`'s parameters is in its impl fn's terms (R08.1.2): `Self` is the
/// impl's type, the trait's parameters its arguments, and the trait fn's own generics the impl
/// fn's own, which follow the impl's `n_impl`, as its set parameters follow the impl's.
fn in_impl_terms(td: &FnDecl, for_: &Ty, args: &[Ty], n_impl: usize) -> Vec<Ty> {
    let mut tys = vec![for_.clone()];
    tys.extend(args.iter().cloned());
    let own = td.generics.len().saturating_sub(td.owner_generics);
    tys.extend((0..own).map(|j| Ty::Param(n_impl + j)));
    tys
}

/// A parameter with no written type and no trait signature to take one from.
pub(super) fn untyped(at: SourceId, name: &str) -> Msg {
    let m = format!("parameter `{name}` needs a type");
    Msg::at(at, Msg::verdict(cpl_diag::codes::UNKNOWN_TYPE, m))
}
/// The trait fn's type `t` for one an impl fn leaves out (R08.1.2). It names the trait fn's own
/// generics as the impl fn's own, in order, so one past the `declared` generics the impl fn
/// writes is E0204: nothing in the impl fn is that type.
pub(super) fn left_to_trait(
    t: Ty,
    declared: usize,
    at: SourceId,
    what: &str,
    errors: &mut Vec<Msg>,
) -> Ty {
    let mut named = std::collections::BTreeSet::new();
    cpl_ty::ty::params_in(&t, &mut named);
    if named.last().is_none_or(|&i| i < declared) {
        return t;
    }
    let m = format!(
        "{what} leaves its type to the trait's, which names one of the trait fn's generics that the impl's fn does not declare; declare it, or write the type"
    );
    let cause = super::tyconv::items_said(&at.item, errors.len());
    errors.push(Msg::at(at, Msg::verdict(cpl_diag::codes::UNKNOWN_TYPE, m)));
    Ty::Error(cause)
}

/// An `impl Trait for T` body holds only the trait's members and its supertraits' (R08.1.2):
/// any other name is E0203, with the member it is closest to or a move to `impl T:`.
/// Each member the impl leaves out that its trait gives no default it takes: one with no
/// default, or a `= self` one whose type `Self` is not (R08.1.1, decision 714). One it takes
/// is filled.
fn required(
    (traits, fns, syms): (&Keyed<TraitId, TraitDecl>, &Keyed<FnId, FnDecl>, &mut Syms),
    form: &ImplForm,
    tref: &TraitRef,
    (for_, n_impl, overridden): (&Ty, usize, &[(usize, String, SourceId)]),
    filled: &mut Vec<FnForm>,
    (missing, placed): (&mut Vec<String>, &mut Vec<(SourceId, String)>),
) {
    use cpl_syntax::ast::AstNode as _;
    if std::iter::once(for_)
        .chain(&tref.args)
        .any(|t| matches!(t, Ty::Error(_)))
    {
        return;
    }
    let td = &traits[tref.tr];
    let mut ms: Vec<(Sym, FnId)> = td.methods.iter().map(|(&n, &f)| (n, f)).collect();
    ms.sort_by_key(|&(n, _)| syms.text(n).to_string());
    let tname = td.name.clone();
    let written = |t: &TyForm| match t {
        TyForm::Written(t) => Some(t.syntax().text().to_string()),
        _ => None,
    };
    let self_text = written(&form.self_ty).unwrap_or_else(|| "the type".to_string());
    let head = (form.trait_.as_ref())
        .and_then(written)
        .unwrap_or_else(|| tname.clone());
    let trait_arg = |i: usize| match &form.trait_ {
        Some(TyForm::Written(cpl_syntax::ast::Type::Path(p))) => {
            (tyconv::generic_args(p).get(i)).map(|a| a.syntax().text().to_string())
        }
        _ => None,
    };
    for (n, tm) in ms {
        let tf = &fns[tm];
        let given = form
            .methods
            .iter()
            .chain(filled.iter())
            .any(|m| m.name == n);
        if given {
            continue;
        }
        let name = syms.text(n).to_string();
        // A default body assumes the defaults of the associated types it names (R08.1.9), so
        // an impl that overrides one writes the method.
        if !tf.bodiless() {
            let mut named = std::collections::BTreeSet::new();
            for t in tf.params.iter().map(|p| &p.ty).chain([&tf.ret]) {
                cpl_ty::ty::params_in(t, &mut named);
            }
            if let Some((_, a, at)) = overridden.iter().find(|(i, ..)| named.contains(i)) {
                placed.push((at.clone(), format!(
                    "`impl {head} for {self_text}` writes `{a}`, so it gives `{name}`, whose default assumes `{a}`'s default (R08.1.9)"
                )));
            }
            continue;
        }
        if !traits[tref.tr].self_defaults.contains(&n) {
            missing.push(format!(
                "`impl {head} for {self_text}` does not give `{name}`, which `{tname}` has no default for (R08.1.1)"
            ));
            continue;
        }
        let getter = tf.getter;
        let ret = Subst {
            tys: &in_impl_terms(tf, for_, &tref.args, n_impl),
            sets: &[],
        }
        .ty(&tf.ret);
        if ret == *for_ {
            filled.push(crate::synth::self_value(n, getter, form.span, syms));
            continue;
        }
        let ret_text = match tf.ret {
            Ty::Param(i @ 1..) => trait_arg(i - 1),
            _ => None,
        };
        let ret_text = ret_text.map_or("its type".to_string(), |t| format!("`{t}`"));
        missing.push(format!(
            "`impl {head} for {self_text}` does not give `{name}`, and its default `= self` applies only where `Self` is {ret_text}, not `{self_text}` (decision 714)"
        ));
    }
}

fn not_members(
    d: &mut Decls,
    (mid, item): (ModId, &ItemId),
    form: &ImplForm,
    tr: TraitId,
    for_: &Ty,
) {
    let (mut members, mut olds): (Vec<String>, Vec<String>) = Default::default();
    let (mut seen, mut todo) = (HashSet::new(), vec![tr]);
    while let Some(t) = todo.pop() {
        if !seen.insert(t) {
            continue;
        }
        let td = &d.traits[t];
        members.extend(td.methods.keys().map(|&m| d.text(m).to_string()));
        // A member's old name is E0605, naming the new one (R04.2.26).
        olds.extend(
            td.methods
                .values()
                .flat_map(|&m| d.f(m).was.iter().cloned()),
        );
        members.extend(td.assoc.iter().cloned());
        todo.extend(td.supers.iter().map(|r| r.tr));
    }
    let written = (form.methods.iter().map(|m| (m.name, m.span, Written::Fn)))
        .chain(form.lets.iter().map(|l| (l.name, l.span, Written::Member)))
        .chain(
            form.assoc
                .iter()
                .map(|(n, sp, _)| (*n, *sp, Written::AssocType)),
        );
    let tname = &d.traits[tr].name;
    let mut out = Vec::new();
    for (name, span, kind) in written {
        let kind = kind.label();
        let name = d.text(name);
        if members.iter().chain(&olds).any(|m| m == name) {
            continue;
        }
        let help = match cpl_diag::closest(name, members.iter().map(String::as_str)) {
            Some(c) => format!("`{tname}`'s member is `{c}`"),
            None => match for_ {
                Ty::Struct(s, ..) => {
                    let ty = &d.structs[s].name;
                    format!("a helper of the type's own goes in `impl {ty}:`")
                }
                _ => "a helper of the type's own goes in the type's own `impl`".to_string(),
            },
        };
        let text = format!("`{tname}` has no {kind} `{name}`");
        let verdict = Msg::verdict(cpl_diag::codes::UNKNOWN_FIELD, text);
        out.push(Msg {
            help: Some(help),
            ..Msg::at(item.at(Span::new(span.start, span.start)), verdict)
        });
    }
    d.module_or_program_errors(mid, out);
}

/// What an impl writes that its trait may not declare, as its E0201 names it.
#[derive(Clone, Copy)]
enum Written {
    Fn,
    Member,
    AssocType,
}

impl Written {
    fn label(self) -> &'static str {
        match self {
            Written::Fn => "fn",
            Written::Member => "member",
            Written::AssocType => "associated type",
        }
    }
}

/// Whether `trace` fillers `a` and `b` may take one type: their parameters meet and no
/// bound either asks there is one no impl may give (R11.6.1).
pub(super) fn traces_meet(d: &Decls, a: FnId, b: FnId) -> bool {
    let (fa, fb) = (&d.fns[a], &d.fns[b]);
    let (Some(pa), Some(pb)) = (fa.params.first(), fb.params.first()) else {
        return false;
    };
    let mut m = super::impls::Meet::default();
    if !m.unify((false, &pa.ty), (true, &pb.ty)) {
        return false;
    }
    let side = |s: bool, bs: &[(usize, TraitRef)]| {
        (bs.iter())
            .map(|(k, r)| (r.tr, m.var((s, *k))))
            .collect::<Vec<_>>()
    };
    let mut bs = side(false, &fa.bounds);
    bs.extend(side(true, &fb.bounds));
    d.never_held(bs).is_empty()
}

/// A derived impl's trait: its head named where the trait is declared, its arguments here.
fn home_trait_ref<'a>(
    cx: &mut TyCx<'a>,
    home: &'a dyn tyconv::Scope,
    tr: &TyForm,
    errors: &mut Vec<Msg>,
) -> Option<TraitRef> {
    let own_names = cx.names;
    cx.names = home;
    let head = match tr {
        TyForm::Named(n, _) => trait_ref(cx, &TyForm::Named(*n, Vec::new()), errors),
        other => trait_ref(cx, other, errors),
    };
    cx.names = own_names;
    let mut r = head?;
    if let TyForm::Named(_, args) = tr {
        r.args = args.iter().map(|a| conv_form(cx, a, errors)).collect();
    }
    Some(r)
}

/// How a receiver is taken: written `mut`, or `mut` in the trait signature it implements.
pub(super) fn receiver_mode(p: &forms::ParamForm, sig: Option<&TraitSig>) -> SelfMode {
    match p.mutable || sig.is_some_and(|s| s.self_mode == SelfMode::Mut) {
        true => SelfMode::Mut,
        false => SelfMode::Value,
    }
}
