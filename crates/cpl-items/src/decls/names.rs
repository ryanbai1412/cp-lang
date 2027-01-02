//! Pass one of collecting declarations, per form: the form gets its id and its name in its
//! module, and fills the roles it is marked with.
use super::collect::{again, misplaced_role, once, operator_method, unimplemented};
use super::forms::{AttrForm, StructForm, TraitForm};
use super::*;
use crate::attrs::Decorator;
use cpl_base::ids::ItemId;
use cpl_syntax::ast::AstNode as _;
use cpl_syntax::grammar::RoleMember;

/// Register the head of an overload set under its ordinary call name.
pub(super) fn register_fn(
    d: &mut Decls,
    own: &mut super::collect::OwnNames,
    public: &super::collect::PublicNames,
    getters: &mut SymMap<FnId>,
    mid: ModId,
    f: &forms::FnForm,
    item: &ItemId,
) {
    let fid = push_fn(d, mid, item.clone(), f, FREE);
    // Only a trait's member may leave its body out (grammar 1.6: `fn_decl`).
    if matches!(f.body, forms::BodyForm::None) && !f.receiver_getter() {
        let msg = "a fn needs a body: `:` and a block, or `= expr`".to_string();
        (d.misdeclared).push((item.at(f.span), cpl_diag::codes::EXPECTED_BLOCK, msg));
    }
    if mid == d.program && f.receiver_getter() {
        if let Some(first) = getters.insert(f.name, fid) {
            d.join_overloads(first, fid, item, f.span);
        }
        return;
    }
    let mi = mid.0;
    let own = &mut own[mi];
    let public = &public[mi];
    let name = d.text(f.name).to_string();
    if public.contains(&name) && d.f(fid).self_ty.is_some() {
        d.methods.entry(f.name).or_default().push(fid);
    }
    let Ok(inserted) = crate::scope::bind_fn(own, name, fid, |first, next| {
        Ok::<_, std::convert::Infallible>(d.join_overloads(first, next, item, f.span))
    });
    if inserted {
        Arc::make_mut(&mut d.views[mi]).insert(f.name, Named::Fn(fid));
    }
}

/// A local receiver-only fold and a core function taking at least two
/// arguments have disjoint free-call arities (R11.3.3). An ordinary local
/// function still shadows the core name.
pub(super) fn core_overloads(d: &mut Decls, sc: &Scopes, mi: usize, core: ModId) {
    for (name, local) in sc.modules[mi].own.iter() {
        let Named::Fn(first) = *local else { continue };
        let receiver_only = |id| {
            let f = d.f(id);
            f.self_mode != SelfMode::None && positional_range(f).1 == Some(0)
        };
        let rest = d.overloads.get(&first).map_or(&[][..], Vec::as_slice);
        if !receiver_only(first) || !rest.iter().copied().all(receiver_only) {
            continue;
        }
        let Some(Named::Fn(free)) = exported(sc, core.0, name) else {
            continue;
        };
        let f = d.f(free);
        if f.self_mode == SelfMode::None && positional_range(f).0 >= 2 {
            d.overloads.entry(first).or_default().push(free);
        }
    }
}

/// Where decorator `x` is written, or `at` for one the compiler made.
pub(super) fn attr_at(x: &AttrForm, at: Span) -> Span {
    x.node.as_ref().map_or(at, |n| n.syntax().span())
}

/// The roles a form is marked with: each `@role(..)` and the role it names, if it names one.
fn roles(attrs: &[AttrForm]) -> impl Iterator<Item = (&AttrForm, Option<Role>)> {
    (attrs.iter())
        .filter(|x| x.attr == Decorator::Role)
        .map(|x| (x, form_role(x)))
}

/// The word `@word(name)` names: a call of it builds the struct (R06.4.15).
fn word_of(attrs: &[AttrForm]) -> Option<String> {
    let x = attrs.iter().find(|x| x.attr == Decorator::Word)?;
    let arg = x.node.as_ref()?.args()?.args().next()?.value()?;
    let cpl_syntax::ast::Expr::Name(n) = arg else {
        return None;
    };
    Some(n.ident()?.text().to_string())
}

/// A struct in view with `@word(name)`: `name` names it too, unless something else does
/// (R06.4.15), so `prefix(a)` is `Prefix(a)`.
pub(super) fn word_names(d: &mut Decls, v: &mut View) {
    let words: Vec<(String, StructId)> = (v.values())
        .filter_map(|x| {
            if let Named::Struct(s) = x {
                Some((d.structs[*s].word.clone()?, *s))
            } else {
                None
            }
        })
        .collect();
    for (w, s) in words {
        v.entry(d.syms.intern(&w)).or_insert(Named::Struct(s));
    }
}

/// Struct `sd`: its id, its name among `own`, and the roles and tables it fills.
/// Where each of `sd`'s `const P: Int` generics sits among its generics.
fn value_params(sd: &StructForm) -> Vec<usize> {
    (sd.value_params.iter())
        .filter_map(|v| sd.generics.iter().position(|g| g == v))
        .collect()
}
pub(super) fn name_struct(
    d: &mut Decls,
    own: &mut std::collections::BTreeMap<String, Named>,
    mid: ModId,
    item: &ItemId,
    sd: &StructForm,
) -> StructId {
    let id: StructId = d.structs.next_id(item);
    let n = sd.generics.len();
    let name = d.text(sd.name).to_string();
    // One of a name and another arity is a sibling of the first; one of the same arity is a
    // duplicate (R02.11.4).
    match own.get(&name) {
        Some(&Named::Struct(f)) => {
            let first = (f, d.structs[f].generics.len());
            let of_name =
                (Arc::make_mut(&mut d.struct_arity).entry(f)).or_insert_with(|| vec![first]);
            match of_name.iter().any(|(_, k)| *k == n) {
                true => d.errors.push(Msg::at(
                    item.at(sd.span),
                    Msg::verdict(
                        cpl_diag::codes::DUPLICATE_DEFINITION,
                        format!("a second struct `{name}` with {n} type parameters (R02.11.4)"),
                    ),
                )),
                false => of_name.push((id, n)),
            }
        }
        _ => _ = own.insert(name.clone(), Named::Struct(id)),
    }
    for (x, role) in roles(&sd.attrs) {
        // The tuple role takes one struct per field count (R02.5.1).
        if role == Some(Role::Tuple) {
            let n = sd.fields.len();
            match d.claims.tuples.contains_key(&n) {
                true => d.errors.push(again(item, sd.span, "role(tuple)")),
                false => Arc::make_mut(&mut d.claims).add(id, crate::sig::Claim::Tuple(n)),
            }
            continue;
        }
        let slot = match role {
            Some(Role::Option) => &mut d.roles.option,
            Some(Role::Recipe) => &mut d.roles.recipe,
            Some(Role::Comprehension) => &mut d.roles.comprehension,
            Some(Role::Entry) => &mut d.roles.entry,
            Some(Role::Cuts) => &mut d.roles.cut,
            Some(Role::List) => &mut d.sugar.list,
            Some(Role::Str) => &mut d.sugar.str,
            Some(Role::Map) => &mut d.sugar.map,
            Some(Role::Array) => &mut d.sugar.array,
            Some(Role::Pack) => &mut d.roles.pack,
            Some(Role::Interactor) => &mut d.roles.interactor,
            _ => {
                let at = item.at(attr_at(x, sd.span));
                d.errors.push(misplaced_role(item, at, role, "struct"));
                continue;
            }
        };
        let dup = again(
            item,
            sd.span,
            &format!("role({})", role.map_or("", Role::name)),
        );
        once(slot, id, dup, &mut d.errors);
    }
    let member = sd.attrs.iter().find(|x| x.attr == Decorator::Member);
    if let Some(m) = member.and_then(AttrForm::name_arg) {
        let m = d.syms.intern(&m);
        Arc::make_mut(&mut d.claims).add(id, crate::sig::Claim::Member(m));
    }
    let mut consts = crate::sym::SymMap::default();
    for (c, ty, init) in &sd.consts {
        consts.insert(*c, d.consts.next_id(item));
        let ty = ty.as_ref().map(|t| d.syntax.refer(item, t));
        d.consts.push(
            item,
            LibConst {
                module: mid,
                name: format!("{name}.{}", d.text(*c)),
                item: item.clone(),
                ty,
                init: d.syntax.refer(item, init),
            },
        );
    }
    d.structs.push(
        item,
        StructDecl {
            local_name: sd.local_name,
            name,
            word: word_of(&sd.attrs),
            record: sd.record,
            value_params: value_params(sd),
            generics: sd.generics.iter().map(|g| d.text(*g).to_string()).collect(),
            fields: Vec::new(),
            var_fields: Vec::new(),
            pub_fields: Vec::new(),
            cached: Vec::new(),
            field_at: Vec::new(),
            spelled: Vec::new(),
            type_names: Vec::new(),
            defaults: Vec::new(),
            module: mid,
            item: item.clone(),
            n_sets: 0,
            methods: crate::sym::SymMap::default(),
            laws: Vec::new(),
            consts,
            shaped: crate::sym::SymMap::default(),
            ctor: None,
            variants: Vec::new(),
            values: Vec::new(),
            bounds: Vec::new(),
            owned: Vec::new(),
            broken: None,
        },
    );
    // Named before any type is read, so `Rebased<S>` anywhere leaves its `Idx` out.
    for (n, size) in &sd.domains {
        let Some(k) = sd.generics.iter().position(|g| g == n) else {
            continue;
        };
        let shown = format!("{}.{}", d.structs[id].name, d.text(*n));
        let c = d.fresh_dom(item, shown);
        d.structs[id].owned.push((k, c, node_ref(item, size)));
    }
    id
}

/// Trait `t`: its id, its name among `own`, the roles it fills, and the operator or literal it
/// is the trait of.
pub(super) fn name_trait(
    d: &mut Decls,
    own: &mut std::collections::BTreeMap<String, Named>,
    mid: ModId,
    item: &ItemId,
    t: &TraitForm,
) -> TraitId {
    let id: TraitId = d.traits.next_id(item);
    for (x, role) in roles(&t.attrs) {
        let Some(slot) = trait_role_slot(&mut d.roles, role) else {
            let at = item.at(attr_at(x, t.span));
            d.errors.push(misplaced_role(item, at, role, "trait"));
            continue;
        };
        let dup = again(item, t.span, "role(..)");
        once(slot, id, dup, &mut d.errors);
        let role = role.map_or("", Role::name);
        let members = RoleMember::ALL.into_iter().map(RoleMember::spelling);
        for (_, m) in members.filter(|(r, _)| *r == role) {
            if !t.methods.iter().any(|f| d.syms.text(f.name) == m) {
                let msg = Msg::verdict(
                    cpl_diag::codes::UNRESOLVED_NAME,
                    format!("`@role({role})` is a trait declaring `{m}`, which this one lacks"),
                );
                d.errors.push(Msg::at(item.at(attr_at(x, t.span)), msg));
            }
        }
    }
    let lit = t.attrs.iter().find(|x| x.attr == Decorator::Literal);
    if let Some(text) = lit.and_then(AttrForm::str_arg) {
        let text = d.syms.intern(&text);
        match d.literals.iter().any(|(o, _)| *o == text) {
            true => d
                .errors
                .push(again(item, t.span, Decorator::Literal.name())),
            false => d.literals.push((text, id)),
        }
    }
    let op = t.attrs.iter().find(|x| x.attr == Decorator::Operator);
    if let Some(text) = op.and_then(AttrForm::str_arg) {
        let m = operator_method(t);
        let text = d.syms.intern(&text);
        let method = |tr: &TraitId| d.operator_methods.get(tr).copied();
        match (d.operators.iter()).any(|(o, tr)| *o == text && method(tr) == m) {
            true => d
                .errors
                .push(again(item, t.span, Decorator::Operator.name())),
            false => {
                d.operators.push((text, id));
                d.operator_methods.extend(m.map(|m| (id, m)));
            }
        }
    }
    let name = d.text(t.name).to_string();
    own.insert(name.clone(), Named::Trait(id));
    let unimplemented = unimplemented(item, &t.attrs, &mut d.errors);
    d.traits.push(
        item,
        TraitDecl {
            public: t.public,
            derived: t.attrs.iter().any(|x| x.attr == Decorator::Derive),
            plain: roles(&t.attrs).any(|(_, r)| r == Some(Role::Plain)),
            copies_fns: roles(&t.attrs).any(|(_, r)| r == Some(Role::Clone)),
            name,
            module: mid,
            alias: t.alias,
            supers: Vec::new(),
            wheres: Vec::new(),
            methods: crate::sym::SymMap::default(),
            laws: Vec::new(),
            defaults: Vec::new(),
            assoc: Vec::new(),
            assoc_bounds: Vec::new(),
            unimplemented,
            // A `without` form's trait is compiler-declared too, but met by its impls, not by
            // fields: it is the one with an associated type, the remainder.
            row: t.record && t.assoc.is_empty(),
            self_defaults: Vec::new(),
        },
    );
    id
}

/// The trait slot of role `$r` in `$roles`, borrowed by `$at` (`&` or `&mut`); `None` for a role
/// no trait fills.
macro_rules! trait_slot {
    ($roles:expr, $r:expr, $($at:tt)*) => {
        match $r {
            Role::Iteration => { $($at)* $roles.iteration }
            Role::Positions => { $($at)* $roles.domain }
            Role::Order => { $($at)* $roles.order }
            Role::Convert => { $($at)* $roles.convert }
            Role::BatchSource => { $($at)* $roles.batch_source }
            Role::ReadsAs => { $($at)* $roles.reads_as }
            Role::FromInt => { $($at)* $roles.from_int }
            Role::Counted => { $($at)* $roles.counted }
            Role::RangeBounds => { $($at)* $roles.bounds }
            Role::Endpoint => { $($at)* $roles.endpoint }
            Role::DeriveFields => { $($at)* $roles.derive_fields }
            Role::DeriveParts => { $($at)* $roles.derive_parts }
            Role::DeriveNamed => { $($at)* $roles.derive_named }
            Role::MemoTable => { $($at)* $roles.memo_table }
            Role::Random => { $($at)* $roles.random }
            Role::Uniform => { $($at)* $roles.uniform }
            Role::Lawful => { $($at)* $roles.lawful }
            Role::Views => { $($at)* $roles.views }
            Role::Indexed => { $($at)* $roles.indexed }
            Role::Plain => { $($at)* $roles.plain }
            Role::Clone => { $($at)* $roles.clone }
            Role::Finite => { $($at)* $roles.finite }
            _ => return None,
        }
    };
}

/// The table slot of a trait's `@role(..)`, if a trait may fill it.
fn trait_role_slot(r: &mut Roles, role: Option<Role>) -> Option<&mut Option<TraitId>> {
    Some(trait_slot!(r, role?, &mut))
}

impl Roles {
    /// The trait filling role `r`, if a trait fills it.
    pub fn trait_of(&self, r: Role) -> Option<TraitId> {
        *trait_slot!(self, r, &)
    }
    /// The slot of trait role `r`, or `None` when a trait cannot fill it.
    pub(crate) fn trait_slot(&mut self, r: Role) -> Option<&mut Option<TraitId>> {
        trait_role_slot(self, Some(r))
    }
}
