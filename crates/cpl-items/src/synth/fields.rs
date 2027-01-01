//! Structural trait implementations for records and tuples (R08.1.7).
use super::*;
use crate::ty::StructId;

fn field_candidate(t: &TraitForm) -> bool {
    !t.alias
        && t.supers.is_empty()
        && !t.methods.is_empty()
        && t.assoc.is_empty()
        && !t
            .attrs
            .iter()
            .any(|a| matches!(a.attr, Decorator::Role | Decorator::Derive))
}

fn requires_field(f: &FnForm) -> bool {
    // A getter defaulting to self can still project a record field (decision 714).
    matches!(f.body, BodyForm::None)
        || (is_self_value(&f.body) && f.attrs.iter().any(|a| a.attr == Decorator::Get))
}

fn implementation(t: &TraitForm, generics: Vec<Sym>, self_ty: TyForm) -> ImplForm {
    ImplForm {
        attrs: Vec::new(),
        generics,
        bounds: Vec::new(),
        field_bounds: Vec::new(),
        trait_: Some(TyForm::Named(
            t.name,
            (0..t.generics.len()).map(TyForm::Param).collect(),
        )),
        self_ty,
        assoc: Vec::new(),
        methods: Vec::new(),
        lets: Vec::new(),
        derived: false,
        trait_home: None,
        span: t.span,
    }
}

/// Tuples have no named fields. Only traits without required members match.
/// Use the tuple role by arity even if a local type shadows its name.
pub(crate) fn tuple_trait_impls(
    forms: &[&[(ItemId, Form)]],
    building: &[bool],
    tuples: &std::collections::BTreeMap<usize, StructId>,
    syms: &mut crate::sym::Syms,
) -> Vec<(ModId, ItemId, Form, StructId)> {
    let mut out = Vec::new();
    for (mi, items) in forms.iter().enumerate().filter(|(mi, _)| building[*mi]) {
        for (item, form) in *items {
            let Form::Trait(t) = form else { continue };
            if !field_candidate(t) || !t.generics.is_empty() || t.methods.iter().any(requires_field)
            {
                continue;
            }
            for (&arity, &id) in tuples {
                let generics = (0..arity)
                    .map(|i| syms.intern(&format!("$element{i}")))
                    .collect();
                let imp = implementation(t, generics, TyForm::Tuple(arity));
                out.push((ModId(mi), item.clone(), Form::Impl(imp), id));
            }
        }
    }
    out
}

/// Per record with a field for each required getter (R08.1.7),
/// a bodiless impl of it, written with the trait: `impl<V, A> Target<V> for (to: V, w: A)`, its
/// members then met by the fields (R12.11.3). A written impl replaces it.
pub(crate) fn field_trait_impls(
    items: &[(ItemId, Form)],
    shapes: &[Vec<String>],
    syms: &mut crate::sym::Syms,
) -> Vec<(ItemId, String, ImplForm)> {
    let mut out = Vec::new();
    for (item, form) in items {
        let Form::Trait(t) = form else {
            continue;
        };
        if !field_candidate(t) {
            continue;
        }
        let getter = |f: &FnForm| f.attrs.iter().any(|a| a.attr == Decorator::Get);
        let member = |f: &FnForm| {
            let Some(TyForm::Written(ty)) = &f.ret else {
                return None;
            };
            (f.params.len() <= 1 && getter(f) && writable(ty)).then(|| (f.name, ty.clone()))
        };
        let Some(members) = t
            .methods
            .iter()
            .filter(|m| requires_field(m))
            .map(member)
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        let mut taken: Vec<String> = t
            .generics
            .iter()
            .map(|g| syms.text(*g).to_string())
            .collect();
        for (_, ty) in &members {
            let names = ty.syntax().descendants().filter_map(next::PathType::cast);
            taken.extend(names.map(|p| crate::cycles::path_text(&p)));
        }
        let fresh: Vec<String> = (b'A'..=b'Z')
            .map(|c| (c as char).to_string())
            .filter(|c| !taken.contains(c))
            .collect();
        if members.is_empty() && !t.generics.is_empty() {
            continue;
        }
        for fs in shapes {
            let names: Vec<Sym> = fs.iter().map(|f| syms.intern(f)).collect();
            if !members.iter().all(|(m, _)| names.contains(m)) {
                continue;
            }
            let mut generics = t.generics.clone();
            let mut extra = fresh.iter();
            let mut fields = Vec::new();
            for f in &names {
                match members.iter().find(|(m, _)| m == f) {
                    Some((_, ty)) => fields.push((*f, TyForm::Written(ty.clone()))),
                    None => {
                        let Some(g) = extra.next() else { break };
                        generics.push(syms.intern(g));
                        fields.push((*f, TyForm::Param(generics.len() - 1)));
                    }
                }
            }
            if fields.len() != fs.len() {
                continue;
            }
            let imp = implementation(t, generics, TyForm::Record(fields));
            out.push((item.clone(), crate::records::name(fs), imp));
        }
    }
    out
}
