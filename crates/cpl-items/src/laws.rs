//! A struct's or trait's `law`s as a derived `laws` member: `impl Lawful<S> for X`, whose one member's
//! body `SynthBody::Laws` lists each law (R08.3.5, decision 576, check.md 4d).

use crate::decls::forms::{BoundForm, FnForm, Form, ImplForm, StructForm, TyForm};
use crate::decls::{form_fills, generic_args, path_text, ModId, Role};
use crate::sym::{Sym, Syms};
use crate::synth::{derived_impl, plain, synth_fn, SynthBody};
use cpl_base::ids::ItemId;
use cpl_diag::Span;
use cpl_syntax::ast::GenericArg;
use cpl_syntax::ast::{self as next, AstNode as _};

/// The `@role(lawful)` trait, the module declaring it and its one member, with the `@role(list)`
/// struct a pool of samples is.
pub(crate) struct Lawful {
    tr: Sym,
    pub(crate) home: ModId,
    member: FnForm,
    list: Sym,
    /// Each trait that declares laws: its name, module, parameters and laws.
    traits: Vec<(Sym, ModId, Vec<Sym>, Vec<FnForm>)>,
}

pub(crate) fn lawful(forms: &[(ModId, &Form)]) -> Option<Lawful> {
    let list = forms.iter().find_map(|(_, f)| {
        let Form::Struct(sd) = f else { return None };
        form_fills(&sd.attrs, Role::List).then_some(sd.name)
    })?;
    let traits = (forms.iter())
        .filter_map(|(m, f)| {
            let Form::Trait(t) = f else { return None };
            let laws = (!t.laws.is_empty()).then(|| t.laws.clone())?;
            Some((t.name, *m, t.generics.clone(), laws))
        })
        .collect::<Vec<_>>();
    forms.iter().find_map(|(m, f)| {
        let Form::Trait(t) = f else { return None };
        form_fills(&t.attrs, Role::Lawful).then_some(())?;
        Some(Lawful {
            tr: t.name,
            home: *m,
            member: t.methods.first()?.clone(),
            list,
            traits: traits.clone(),
        })
    })
}

/// What `items` derive structurally: `module_derived`'s impls, then each struct's `Lawful`.
pub(crate) fn derived(
    items: &[(ItemId, Form)],
    each: &[(Sym, ModId, crate::synth::Derivable)],
    cmp: &[(Sym, Sym, bool, ModId)],
    lw: Option<&Lawful>,
    syms: &mut Syms,
) -> Vec<(ItemId, String, ImplForm, bool)> {
    let mut out = crate::synth::module_derived(items, each, cmp, syms);
    out.extend(module_laws(items, lw, syms));
    out
}

/// The `Lawful` impl of each struct among `items` that declares a law, and of each impl of a
/// trait that does, where std has `Lawful`.
fn module_laws(
    items: &[(ItemId, Form)],
    lw: Option<&Lawful>,
    syms: &mut Syms,
) -> Vec<(ItemId, String, ImplForm, bool)> {
    let mut out = Vec::new();
    let Some(lw) = lw else { return out };
    for (item, f) in items {
        let made = if let Form::Struct(sd) = f {
            struct_laws(sd, lw, syms)
        } else if let Form::Impl(imp) = f {
            impl_laws(imp, lw, syms)
        } else {
            None
        };
        out.extend(made.map(|(name, imp)| (item.clone(), name, imp, false)));
    }
    out
}

/// `impl Lawful<S> for X` for a struct `X` that declares laws and writes no `laws`.
fn struct_laws(sd: &StructForm, lw: &Lawful, syms: &mut Syms) -> Option<(String, ImplForm)> {
    if sd.methods.iter().any(|m| m.name == lw.member.name) {
        return None;
    }
    let (samples, body) = samples(&sd.laws, None, &|_| None, syms)?;
    let f = laws_fn(lw, body, sd.span, syms);
    let mut imp = derived_impl(
        sd.name,
        &sd.generics,
        lw.tr,
        Some(lw.home),
        vec![f],
        sd.span,
    );
    imp.trait_ = Some(TyForm::Named(lw.tr, vec![sample_ty(lw, samples, syms)]));
    // A law's `where` bounds are the impl's: `laws` exists where every law can be checked.
    for b in sd.laws.iter().flat_map(|l| &l.bounds) {
        if !imp.bounds.contains(b) {
            imp.bounds.push(b.clone());
        }
    }
    Some((syms.text(sd.name).to_string(), imp))
}

/// `impl Lawful<S> for X` from `impl Tr<A, ..> for X` where `Tr` declares laws and the impl
/// writes no `laws`: a law parameter written as `Tr`'s parameter reads as the impl's argument
/// for it, and `Self` as `X`. A law's `where` bound on a parameter the impl passes one of its
/// own parameters for bounds that one; on a type the impl names, the law's check says it.
/// Traits are matched by name, as the other derives match theirs.
fn impl_laws(imp: &ImplForm, lw: &Lawful, syms: &mut Syms) -> Option<(String, ImplForm)> {
    let (n, args) = head(imp.trait_.as_ref()?, syms)?;
    let (_, home, generics, laws) = lw.traits.iter().find(|t| t.0 == n)?;
    if imp.derived || imp.methods.iter().any(|m| m.name == lw.member.name) {
        return None;
    }
    let params: Vec<(String, TyForm)> = std::iter::once(("Self".to_string(), imp.self_ty.clone()))
        .chain((generics.iter().map(|g| syms.text(*g).to_string())).zip(args.iter().cloned()))
        .collect();
    let subst = |text: &str| (params.iter()).find_map(|(p, t)| (p == text).then(|| t.clone()));
    let (samples, body) = samples(laws, Some((*home, n)), &subst, syms)?;
    let (name, _) = head(&imp.self_ty, syms)?;
    let name = syms.text(name).to_string();
    let mut bounds = imp.bounds.clone();
    for b in laws.iter().flat_map(|l| &l.bounds) {
        let arg = generics
            .iter()
            .position(|g| *g == b.param)
            .and_then(|i| args.get(i));
        let own = arg
            .and_then(|a| head(a, syms))
            .filter(|(p, a)| a.is_empty() && imp.generics.contains(p));
        if let Some((param, _)) = own {
            let b = BoundForm {
                param,
                tr: b.tr.clone(),
            };
            if !bounds.contains(&b) {
                bounds.push(b);
            }
        }
    }
    let f = laws_fn(lw, body, imp.span, syms);
    Some((
        name,
        ImplForm {
            attrs: Vec::new(),
            generics: imp.generics.clone(),
            bounds,
            field_bounds: Vec::new(),
            trait_: Some(TyForm::Named(lw.tr, vec![sample_ty(lw, samples, syms)])),
            self_ty: imp.self_ty.clone(),
            assoc: Vec::new(),
            methods: vec![f],
            lets: Vec::new(),
            derived: true,
            trait_home: Some(lw.home),
            span: imp.span,
        },
    ))
}

/// A trait or type head and its arguments: `Op<Int>` as written or as a derive names it.
fn head(t: &TyForm, syms: &Syms) -> Option<(Sym, Vec<TyForm>)> {
    if let TyForm::Named(n, args) = t {
        return Some((*n, args.clone()));
    }
    let TyForm::Written(next::Type::Path(p)) = t else {
        return None;
    };
    let args = (generic_args(p).into_iter())
        .map(|a| {
            if let GenericArg::Type(t) = a {
                Some(TyForm::Written(t))
            } else {
                None
            }
        })
        .collect::<Option<Vec<_>>>()?;
    Some((syms.get(&path_text(p))?, args))
}

/// The samples of `laws` and the derived body listing them: one pool per distinct written
/// parameter type, in first-use order, each read through `subst` (a trait's parameter as the
/// impl's argument) or else as written; one pool is its `List`, more a record keyed by the
/// written types. None where a law parameter's type is unwritten or not one name.
fn samples(
    laws: &[FnForm],
    of: Option<(ModId, Sym)>,
    subst: &dyn Fn(&str) -> Option<TyForm>,
    syms: &mut Syms,
) -> Option<(Vec<(String, TyForm)>, SynthBody)> {
    let mut pools: Vec<(String, TyForm)> = Vec::new();
    let mut picked = Vec::new();
    for l in laws {
        let mut picks = Vec::new();
        for p in l.params.iter().filter(|p| !p.is_self) {
            let Some(TyForm::Written(t)) = &p.ty else {
                return None;
            };
            let text = pool_name(t)?;
            let k = match pools.iter().position(|(n, _)| *n == text) {
                Some(k) => k,
                None => {
                    let ty = subst(&text).unwrap_or_else(|| TyForm::Written(t.clone()));
                    pools.push((text, ty));
                    pools.len() - 1
                }
            };
            picks.push(k);
        }
        picked.push((l.name, picks));
    }
    let keys = match &pools[..] {
        [] => return None,
        [_] => Vec::new(),
        [_, _, ..] => pools.iter().map(|(n, _)| syms.intern(n)).collect(),
    };
    let body = SynthBody::Laws {
        laws: picked,
        keys,
        of,
    };
    Some((pools, body))
}

/// `S`: the `List` of the one pool, or the record of one `List` per pool keyed by its name.
fn sample_ty(lw: &Lawful, pools: Vec<(String, TyForm)>, syms: &mut Syms) -> TyForm {
    let list = |t: TyForm| TyForm::Named(lw.list, vec![t]);
    match <[_; 1]>::try_from(pools) {
        Ok([(_, t)]) => list(t),
        Err(pools) => TyForm::Record(
            (pools.into_iter())
                .map(|(n, t)| (syms.intern(&n), list(t)))
                .collect(),
        ),
    }
}

/// The derived `laws` member: the trait's signature with `body`.
fn laws_fn(lw: &Lawful, body: SynthBody, span: Span, syms: &mut Syms) -> FnForm {
    let me = plain(syms.intern("self"), span);
    let mut f = synth_fn(lw.member.name, vec![me], body, span);
    f.attrs = lw.member.attrs.clone();
    f
}

/// The name a law parameter's written type keys its pool by: the type when it is one name.
fn pool_name(t: &next::Type) -> Option<String> {
    let text = t.syntax().text().to_string();
    let one = !text.is_empty() && text.chars().all(|c| c.is_alphanumeric() || c == '_');
    one.then_some(text)
}

/// The record shape of the samples of the laws in `m` when they draw from more than one pool:
/// each pool's name, in first-written order, as `samples` keys them.
pub(crate) fn sample_shape(m: &next::Members) -> Option<Vec<String>> {
    let mut names: Vec<String> = Vec::new();
    for l in m.laws() {
        for p in l
            .params()
            .iter()
            .flat_map(|ps| ps.params().collect::<Vec<_>>())
        {
            let n = pool_name(&p.ty()?)?;
            if !names.contains(&n) {
                names.push(n);
            }
        }
    }
    (names.len() > 1).then_some(names)
}
