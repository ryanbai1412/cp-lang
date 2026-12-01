//! A struct's `law`s as its derived `laws` member: `impl Lawful<S> for X`, whose one member's
//! body `SynthBody::Laws` lists each law (R08.3.5, decision 576, check.md 4d).

use crate::decls::forms::{FnForm, Form, ImplForm, StructForm, TyForm};
use crate::decls::{form_fills, ModId, Role};
use crate::sym::{Sym, Syms};
use crate::synth::{derived_impl, plain, synth_fn, SynthBody};
use cpl_next_base::ids::ItemId;
use cpl_next_syntax::ast::{self as next, AstNode as _};

/// The `@role(lawful)` trait, the module declaring it and its one member, with the `@role(list)`
/// struct a pool of samples is.
pub(crate) struct Lawful {
    tr: Sym,
    pub(crate) home: ModId,
    member: FnForm,
    list: Sym,
}

pub(crate) fn lawful(forms: &[(ModId, &Form)]) -> Option<Lawful> {
    let list = forms.iter().find_map(|(_, f)| {
        let Form::Struct(sd) = f else { return None };
        form_fills(&sd.attrs, Role::List).then_some(sd.name)
    })?;
    forms.iter().find_map(|(m, f)| {
        let Form::Trait(t) = f else { return None };
        form_fills(&t.attrs, Role::Lawful).then_some(())?;
        Some(Lawful {
            tr: t.name,
            home: *m,
            member: t.methods.first()?.clone(),
            list,
        })
    })
}

/// What `items` derive structurally: `module_derived`'s impls, then each struct's `Lawful`.
pub(crate) fn derived(
    items: &[(ItemId, Form)],
    each: &[(Sym, ModId, crate::synth::Derivable)],
    cmp: &[(Sym, Sym, bool)],
    lw: Option<&Lawful>,
    syms: &mut Syms,
) -> Vec<(ItemId, String, ImplForm, bool)> {
    let mut out = crate::synth::module_derived(items, each, cmp, syms);
    out.extend(module_laws(items, lw, syms));
    out
}

/// The `Lawful` impl of each struct among `items` that declares a law, where std has `Lawful`.
fn module_laws(
    items: &[(ItemId, Form)],
    lw: Option<&Lawful>,
    syms: &mut Syms,
) -> Vec<(ItemId, String, ImplForm, bool)> {
    let mut out = Vec::new();
    let Some(lw) = lw else { return out };
    for (item, f) in items {
        if let Form::Struct(sd) = f {
            if let Some(imp) = laws_impl(sd, lw, syms) {
                out.push((item.clone(), syms.text(sd.name).to_string(), imp, false));
            }
        }
    }
    out
}

/// `impl Lawful<S> for X`: `S` is `List<P>` when every law parameter is written `P`, else a
/// record of one list per written type, keyed by its text in first-use order. None where `X`
/// writes its own `laws`, declares no law, or a law parameter's type is unwritten.
fn laws_impl(sd: &StructForm, lw: &Lawful, syms: &mut Syms) -> Option<ImplForm> {
    if sd.laws.is_empty() || sd.methods.iter().any(|m| m.name == lw.member.name) {
        return None;
    }
    let mut pools: Vec<(String, TyForm)> = Vec::new();
    let mut laws = Vec::new();
    for l in &sd.laws {
        let mut picks = Vec::new();
        for p in l.params.iter().filter(|p| !p.is_self) {
            let Some(TyForm::Written(t)) = &p.ty else {
                return None;
            };
            let text = pool_name(t)?;
            let k = match pools.iter().position(|(n, _)| *n == text) {
                Some(k) => k,
                None => {
                    pools.push((text, TyForm::Written(t.clone())));
                    pools.len() - 1
                }
            };
            picks.push(k);
        }
        laws.push((l.name, picks));
    }
    let list = |t: &TyForm| TyForm::Named(lw.list, vec![t.clone()]);
    let (samples, keys) = match &pools[..] {
        [] => return None,
        [(_, t)] => (list(t), Vec::new()),
        [_, _, ..] => {
            let keys: Vec<Sym> = pools.iter().map(|(n, _)| syms.intern(n)).collect();
            let fields = keys.iter().zip(&pools).map(|(k, (_, t))| (*k, list(t)));
            (TyForm::Record(fields.collect()), keys)
        }
    };
    let me = plain(syms.intern("self"), sd.span);
    let mut f = synth_fn(
        lw.member.name,
        vec![me],
        SynthBody::Laws { laws, keys },
        sd.span,
    );
    f.attrs = lw.member.attrs.clone();
    let mut imp = derived_impl(
        sd.name,
        &sd.generics,
        lw.tr,
        Some(lw.home),
        vec![f],
        sd.span,
    );
    imp.trait_ = Some(TyForm::Named(lw.tr, vec![samples]));
    // A law's `where` bounds are the impl's: `laws` exists where every law can be checked.
    for b in sd.laws.iter().flat_map(|l| &l.bounds) {
        if !imp.bounds.contains(b) {
            imp.bounds.push(b.clone());
        }
    }
    Some(imp)
}

/// The name a law parameter's written type keys its pool by: the type when it is one name.
fn pool_name(t: &next::Type) -> Option<String> {
    let text = t.syntax().text().to_string();
    let one = !text.is_empty() && text.chars().all(|c| c.is_alphanumeric() || c == '_');
    one.then_some(text)
}

/// The record shape of the samples of the laws in `m` when they draw from more than one pool:
/// each pool's name, in first-written order, as `laws_impl` keys them.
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
