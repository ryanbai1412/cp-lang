//! Records `(lo: Int, hi: V)` (R02.5.2). Each list of field names, in order, is one generic core
//! struct `(lo:, hi:)<A, B>`, so two record types are equal exactly when their field names, order
//! and types are, and fields, constructors, patterns and derived `Eq` and `Ord` are a struct's.
use crate::attrs::Decorator;
use crate::decls::forms::{
    AssocForm, AttrForm, BodyForm, BoundForm, FieldForm, FnForm, ImplForm, ParamForm, StructForm,
    TraitForm, TyForm,
};
use crate::decls::{form_fills, Role};
use crate::sym::{Sym, Syms};
use cpl_diag::Span;
use cpl_ops::intrinsic::{DomainOp, Intrinsic};
use cpl_syntax::ast::{self as next, AstNode as _};
use cpl_ty::prim::Prim;
use std::collections::BTreeSet;

/// The struct a record with these fields is: `(lo:, hi:)`.
pub fn name<S: AsRef<str>>(fields: &[S]) -> String {
    let fs: Vec<String> = fields.iter().map(|f| format!("{}:", f.as_ref())).collect();
    format!("({})", fs.join(", "))
}

/// The core item a record with these fields is, `home` being the core's first item: named by
/// its fields alone, so its id is too (items.md 2c).
pub fn record_item<S: AsRef<str>>(
    home: &cpl_base::ids::ItemId,
    fields: &[S],
) -> cpl_base::ids::ItemId {
    cpl_base::ids::ItemId {
        name: name(fields).into(),
        nth: 0,
        ..home.clone()
    }
}

/// The struct a record with these fields is, numbered with `salt` as the structs are; whether
/// a scope has it is whether it declares that struct.
pub fn record_id<S: AsRef<str>>(
    home: &cpl_base::ids::ItemId,
    salt: u64,
    fields: &[S],
) -> cpl_ty::ty::StructId {
    let key = cpl_base::ids::ItemKey {
        item: record_item(home, fields),
        at: 0,
    };
    cpl_ty::ty::StructId(cpl_base::ids::ItemNo::of_key(salt, &key))
}

/// The trait a row bound `R: (u: V, w: W, ..)` is: `(u:, w:, ..)`, met by every record with
/// those fields (R08.4.1).
pub fn row_name<S: AsRef<str>>(fields: &[S]) -> String {
    let fs: Vec<String> = fields
        .iter()
        .map(|f| format!("{}:, ", f.as_ref()))
        .collect();
    format!("({}..)", fs.concat())
}

/// A record type's written field names, in order, a `domain C` binder's its `C`; a rest has none.
fn field_names(fs: &[next::RecordTypeField]) -> Vec<String> {
    (fs.iter().filter(|f| !f.is_rest()))
        .filter_map(|f| match (f.name(), f.ty()) {
            (Some(n), _) => Some(n.text().to_string()),
            (None, Some(next::Type::DomainBinder(b))) => b.name().map(|n| n.text().to_string()),
            (None, _) => None,
        })
        .collect()
}

fn token_texts(ts: &[cpl_syntax::tree::SyntaxToken]) -> Vec<String> {
    ts.iter().map(|t| t.text().to_string()).collect()
}

/// The member of a row trait that makes `(..r, f: v)` of a record `r`, as `with(f)`.
pub fn update_member(field: &str) -> String {
    format!("with({field})")
}

/// `pub trait (u:, w:, ..)<A, B>: @get fn u(self) -> A; fn with(u)(self, u: A) -> Self; ..` for
/// each row: a getter and an update per field, so each record shape with those fields meets it
/// by its fields, and `(..r, u: x)` of an `r: R` of the row is a call of `with(u)` (R02.5.3).
pub fn row_traits(rows: &[Vec<String>], syms: &mut Syms, span: Span) -> Vec<TraitForm> {
    (rows.iter())
        .filter(|fs| fs.len() <= 26)
        .map(|fs| {
            let generics = capitals(syms, fs.len());
            let mut methods: Vec<FnForm> = (fs.iter().enumerate())
                .map(|(i, f)| {
                    let f = syms.intern(f);
                    // A trait's parameter 0 is `Self`, so its own start at 1.
                    crate::synth::field_requirement(f, TyForm::Param(i + 1), span, syms)
                })
                .collect();
            for (i, f) in fs.iter().enumerate() {
                methods.push(update_requirement(f, i + 1, span, syms));
            }
            TraitForm {
                name: syms.intern(&row_name(fs)),
                public: true,
                attrs: Vec::new(),
                record: true,
                alias: false,
                generic_defaults: vec![None; fs.len()],
                generics,
                supers: Vec::new(),
                wheres: Vec::new(),
                assoc: Vec::new(),
                methods,
                laws: Vec::new(),
                span,
            }
        })
        .collect()
}

/// `fn with(f)(self, f: P) -> Self`, a row trait's update of field `f` of its parameter `P`.
fn update_requirement(f: &str, p: usize, span: Span, syms: &mut Syms) -> FnForm {
    let this = syms.intern("self");
    let param =
        |name: Sym, ty: Option<TyForm>| crate::synth::made_param(name, ty, name == this, span);
    let field = syms.intern(f);
    FnForm {
        value_params: Vec::new(),
        name: syms.intern(&update_member(f)),
        public: true,
        attrs: Vec::new(),
        generics: Vec::new(),
        bounds: Vec::new(),
        field_bounds: Vec::new(),
        params: vec![param(this, None), param(field, Some(TyForm::Param(p)))],
        ret: Some(TyForm::SelfTy),
        yields: false,
        lends: None,
        uses: Vec::new(),
        body: BodyForm::None,
        span,
    }
}

/// `A`, `B`, ..: a made declaration's type parameters, single capitals as the derived impls'
/// bounds expect.
fn capitals(syms: &mut Syms, n: usize) -> Vec<Sym> {
    (b'A'..)
        .take(n)
        .map(|c| syms.intern(&(c as char).to_string()))
        .collect()
}

/// Each fn with a last `..xs` parameter, by name, with the labels of its other parameters: the
/// arguments of a call by any other names are the record `xs` is (R06.1.5).
pub fn variadics(mods: &[crate::modules::Module]) -> Vec<(String, Vec<String>)> {
    mods.iter().flat_map(variadic_fns).collect()
}

/// [`variadics`] of one module, in source order.
pub fn variadic_fns(m: &crate::modules::Module) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    for it in m.items.iter() {
        let Some(next::Decl::Fn(f)) = it.item.decl() else {
            continue;
        };
        let ps: Vec<next::Param> = f
            .params()
            .iter()
            .flat_map(|l| l.params().collect::<Vec<_>>())
            .collect();
        if ps.last().is_some_and(|p| p.is_variadic()) {
            let labels = ps[..ps.len() - 1]
                .iter()
                .filter_map(|p| p.label().or_else(|| p.name()));
            let name = f.name().map_or(String::new(), |n| n.text().to_string());
            out.push((name, labels.map(|t| t.text().to_string()).collect()));
        }
    }
    out
}

/// Keep one field per label in source order. The call still passes every argument,
/// so ordinary argument binding diagnoses a duplicate at its second occurrence.
pub fn pack_labels<S: AsRef<str>>(labels: impl Iterator<Item = S>) -> Vec<S> {
    let mut fields = Vec::new();
    for label in labels {
        if !fields.iter().any(|f: &S| f.as_ref() == label.as_ref()) {
            fields.push(label);
        }
    }
    fields
}

/// What one walk of `mods`' trees, bodies too, finds: each record shape written as a type, a
/// literal or the named arguments of a variadic call past its own labels (R06.1.5); each row
/// bound; each `without` form, in a type or a value. One walk, as a walk builds every node it
/// passes.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Written {
    pub shapes: BTreeSet<Vec<String>>,
    pub rows: BTreeSet<Vec<String>>,
    pub forms: BTreeSet<Form>,
}

pub fn written(mods: &[crate::modules::Module], variadics: &[(String, Vec<String>)]) -> Written {
    let mut w = Written::default();
    let items = mods.iter().flat_map(|m| m.items.iter());
    for n in items.flat_map(|it| it.item.syntax().descendants()) {
        if let Some(t) = next::RecordType::cast(n.clone()) {
            let fs: Vec<_> = t.fields().collect();
            if !fs.iter().any(|f| f.is_rest()) {
                w.shapes.insert(field_names(&fs));
            }
            if fs.iter().any(|f| f.is_rest() && f.ty().is_none()) {
                w.rows.insert(field_names(&fs));
            }
            if let Some(rest) = fs.iter().find(|f| f.is_rest() && f.ty().is_some()) {
                w.forms
                    .insert((field_names(&fs), token_texts(&rest.removed())));
            }
        } else if let Some(e) = next::RecordExpr::cast(n.clone()) {
            let names = || {
                e.fields()
                    .filter_map(|f| f.name())
                    .map(|n| n.text().to_string())
            };
            match e.rest() {
                None => {
                    w.shapes.insert(names().collect());
                }
                Some(rest) if !e.is_update() => {
                    w.forms
                        .insert((names().collect(), token_texts(&rest.removed())));
                }
                Some(_) => {}
            }
        } else if let Some(m) = next::Members::cast(n.clone()) {
            w.shapes.extend(crate::laws::sample_shape(&m));
        } else if let Some(c) = next::CallExpr::cast(n) {
            let Some(next::Expr::Name(n)) = c.callee() else {
                continue;
            };
            let Some(callee) = n.ident() else {
                continue;
            };
            let of_callee = || (variadics.iter()).filter(|(f, _)| f == callee.text());
            if of_callee().next().is_none() {
                continue;
            }
            let labels: Vec<_> = c
                .args()
                .iter()
                .flat_map(|a| a.args().collect::<Vec<_>>())
                .filter_map(|a| a.label())
                .map(|l| l.text().to_string())
                .collect();
            for (_, fixed) in of_callee() {
                let named = pack_labels(labels.iter().filter(|l| !fixed.contains(l)).cloned());
                if !named.is_empty() {
                    w.shapes.insert(named);
                }
            }
        }
    }
    w
}

/// A `without` form, `(to: _, e: _, ..R without (u, v))`: the fields it adds, then those it drops.
pub type Form = (Vec<String>, Vec<String>);

/// The trait a form is, `(to:, e:, ..without u, v)`: met by each record with the fields it drops
/// and none it adds (R08.4.1).
pub fn without_name((prefix, removed): &Form) -> String {
    let fs: Vec<String> = prefix.iter().map(|f| format!("{f}:, ")).collect();
    format!("({}..without {})", fs.concat(), removed.join(", "))
}

/// The form's trait's associated type, the record it makes, and its member that makes it.
pub fn without_member((prefix, removed): &Form) -> String {
    format!("without({}; {})", prefix.join(", "), removed.join(", "))
}

/// The fields a form makes of a record with fields `fs`, its added ones first; none when the
/// record lacks a dropped field or has an added one, or nothing is left.
pub fn without_shape((prefix, removed): &Form, fs: &[String]) -> Option<Vec<String>> {
    let rest: Vec<&String> = fs.iter().filter(|f| !removed.contains(f)).collect();
    let fits = removed.iter().all(|r| fs.contains(r)) && !rest.iter().any(|f| prefix.contains(f));
    let out: Vec<String> = prefix.iter().chain(rest).cloned().collect();
    (fits && !out.is_empty()).then_some(out)
}

/// The shapes the forms make of `shapes` and of what they make, past `shapes`, sorted.
pub fn derived(forms: &[Form], shapes: &[Vec<String>]) -> Vec<Vec<String>> {
    let mut all: BTreeSet<Vec<String>> = shapes.iter().cloned().collect();
    let mut made = BTreeSet::new();
    let mut fresh: Vec<Vec<String>> = shapes.to_vec();
    // A form drops fields it does not add back, so each round's shapes are smaller.
    while !fresh.is_empty() {
        let next: Vec<Vec<String>> = (fresh.iter())
            .flat_map(|fs| forms.iter().filter_map(move |f| without_shape(f, fs)))
            .filter(|s| all.insert(s.clone()))
            .collect();
        made.extend(next.iter().cloned());
        fresh = next;
    }
    made.into_iter().collect()
}

/// `pub trait (to:, e:, ..without u, v)<P0, P1>: type R; fn R(self, to: P0, e: P1) -> Self.R`
/// for each form, `R` its `without_member`.
pub fn without_traits(forms: &[Form], syms: &mut Syms, span: Span) -> Vec<TraitForm> {
    (forms.iter())
        .map(|form| {
            let m = syms.intern(&without_member(form));
            let this = syms.intern("self");
            let self_param = |name: Sym, ty: Option<TyForm>| {
                crate::synth::made_param(name, ty, name == this, span)
            };
            let mut params = vec![self_param(this, None)];
            for (i, f) in form.0.iter().enumerate() {
                params.push(self_param(syms.intern(f), Some(TyForm::Param(i + 1))));
            }
            let build = FnForm {
                value_params: Vec::new(),
                name: m,
                public: true,
                attrs: Vec::new(),
                generics: Vec::new(),
                bounds: Vec::new(),
                field_bounds: Vec::new(),
                params,
                ret: Some(TyForm::SelfAssoc(m)),
                yields: false,
                lends: None,
                uses: Vec::new(),
                body: BodyForm::None,
                span,
            };
            let n = form.0.len();
            TraitForm {
                name: syms.intern(&without_name(form)),
                public: true,
                attrs: Vec::new(),
                record: true,
                alias: false,
                generics: (0..n).map(|i| syms.intern(&format!("P{i}"))).collect(),
                generic_defaults: vec![None; n],
                supers: Vec::new(),
                wheres: Vec::new(),
                assoc: vec![AssocForm {
                    name: m,
                    bounds: Vec::new(),
                    default: None,
                }],
                methods: vec![build],
                laws: Vec::new(),
                span,
            }
        })
        .collect()
}

/// Per form and record shape it fits, its impl: `impl<P0, F0, F1> W<P0> for (u: F0, w: F1)`
/// with `type R = (to: P0, w: F1)` and `fn R(self, to: P0) -> .. = (to: to, w: self.w)`.
pub fn without_impls(
    forms: &[Form],
    shapes: &[Vec<String>],
    syms: &mut Syms,
    span: Span,
) -> Vec<(String, ImplForm)> {
    let mut out = Vec::new();
    let this = syms.intern("self");
    for form in forms {
        let m = syms.intern(&without_member(form));
        let tr = syms.intern(&without_name(form));
        let np = form.0.len();
        for fs in shapes {
            let Some(made) = without_shape(form, fs) else {
                continue;
            };
            // The impl's parameters: `P0..` for the form's added fields, then `F0..` for the
            // record's own.
            let mut generics: Vec<Sym> = (0..np).map(|i| syms.intern(&format!("P{i}"))).collect();
            generics.extend((0..fs.len()).map(|i| syms.intern(&format!("F{i}"))));
            let ty_of = |f: &String| match form.0.iter().position(|p| p == f) {
                Some(k) => TyForm::Param(k),
                None => TyForm::Param(np + fs.iter().position(|x| x == f).unwrap_or(0)),
            };
            let made_ty = TyForm::Record(made.iter().map(|f| (syms.intern(f), ty_of(f))).collect());
            let param = |name: Sym, ty: Option<TyForm>| {
                crate::synth::made_param(name, ty, name == this, span)
            };
            let mut params = vec![param(this, None)];
            for (k, f) in form.0.iter().enumerate() {
                // An added field owns its argument (R05.2.3).
                let mut added = param(syms.intern(f), Some(TyForm::Param(k)));
                added.owned = true;
                params.push(added);
            }
            let added = form.0.iter().map(|f| syms.intern(f)).collect();
            let kept = (made.iter())
                .filter(|f| !form.0.contains(f))
                .map(|f| syms.intern(f))
                .collect();
            let build = FnForm {
                value_params: Vec::new(),
                name: m,
                public: true,
                attrs: Vec::new(),
                generics: Vec::new(),
                bounds: Vec::new(),
                field_bounds: Vec::new(),
                params,
                ret: Some(made_ty.clone()),
                yields: false,
                // The kept fields are `self`'s, lent (R05.7.11).
                lends: Some((false, vec![(this, span)])),
                uses: Vec::new(),
                body: BodyForm::Synth(crate::synth::SynthBody::Without { added, kept }),
                span,
            };
            let imp = ImplForm {
                attrs: Vec::new(),
                generics,
                bounds: Vec::new(),
                field_bounds: Vec::new(),
                trait_: Some(TyForm::Named(tr, (0..np).map(TyForm::Param).collect())),
                self_ty: TyForm::Record(
                    (fs.iter().enumerate())
                        .map(|(k, f)| (syms.intern(f), TyForm::Param(np + k)))
                        .collect(),
                ),
                assoc: vec![(m, span, made_ty)],
                methods: vec![build],
                lets: Vec::new(),
                derived: false,
                trait_home: None,
                span,
            };
            out.push((name(fs), imp));
        }
    }
    out
}

/// `pub struct (lo:, hi:)<A, B>: pub lo: A, pub hi: B` for each shape.
pub fn structs(shapes: &[Vec<String>], syms: &mut Syms, span: Span) -> Vec<StructForm> {
    (shapes.iter())
        .filter(|fs| fs.len() <= 26)
        .map(|fs| {
            let generics = capitals(syms, fs.len());
            let fields = (fs.iter().enumerate())
                .map(|(i, f)| FieldForm {
                    name: syms.intern(f),
                    ty: TyForm::Param(i),
                    public: true,
                    // A record's fields are assignable through a `var` that holds it (R02.1.1).
                    var: true,
                    attrs: Vec::new(),
                    default: None,
                    span,
                })
                .collect();
            StructForm {
                local_name: None,
                value_params: Vec::new(),
                name: syms.intern(&name(fs)),
                public: true,
                attrs: Vec::new(),
                record: true,
                generic_defaults: vec![None; fs.len()],
                generics,
                bounds: Vec::new(),
                fields,
                methods: Vec::new(),
                laws: Vec::new(),
                lets: Vec::new(),
                consts: Vec::new(),
                domains: Vec::new(),
                span,
            }
        })
        .collect()
}

/// The `@role(positions)` trait, in whichever module declares it, and the names of its members marked
/// `dom_count`, `dom_nth` and `dom_ord`: what a domain the compiler declares implements, with
/// the `@role(order)` trait, whose members all have bodies.
pub struct Positions {
    /// The `@role(positions)` trait.
    pub tr: Sym,
    /// The `@role(order)` trait.
    pub order: Option<Sym>,
    pub count: Sym,
    pub nth: Sym,
    pub ord: Sym,
}

/// The positions trait's members, by the intrinsic each one's body is (R04.2.11).
pub fn positions(forms: &[&crate::decls::forms::Form]) -> Option<Positions> {
    use crate::decls::forms::{intrinsic_name, BodyForm};
    use cpl_syntax::ast::{Expr, FnBody};
    let (mut marks, mut order) = (None, None);
    for f in forms {
        if let crate::decls::forms::Form::Trait(t) = f {
            if form_fills(&t.attrs, Role::Positions) {
                marks = Some(t);
            }
            if form_fills(&t.attrs, Role::Order) {
                order = Some(t.name);
            }
        }
    }
    let t = marks?;
    let member = |op: DomainOp| {
        t.methods.iter().find_map(|m| match &m.body {
            BodyForm::Written(Some(FnBody::Expr(Expr::Intrinsic(i))))
                if intrinsic_name(i).and_then(|id| Intrinsic::named(&id))
                    == Some(Intrinsic::Domain(op)) =>
            {
                Some(m.name)
            }
            _ => None,
        })
    };
    Some(Positions {
        tr: t.name,
        order,
        count: member(DomainOp::Count)?,
        nth: member(DomainOp::Nth)?,
        ord: member(DomainOp::Ord)?,
    })
}

/// A record of domains is the product domain over its fields, walked row-major with the last
/// field fastest, as core's tuples are (R04.2.10): per shape, `impl<A: Domain, ..> Domain for
/// (lo: A, ..)` giving the members the `@role(positions)` trait marks `dom_count`, `dom_nth` and
/// `dom_ord`.
pub fn domain_impls(
    positions: Option<&Positions>,
    shapes: &[Vec<String>],
    syms: &mut Syms,
    span: Span,
) -> Vec<(String, ImplForm)> {
    use crate::synth::SynthBody;
    let Some(p) = positions else {
        return Vec::new();
    };
    let (count, nth, ord) = (p.count, p.nth, p.ord);
    let tr = p.tr;
    let this = syms.intern("self");
    let int = syms.intern(Prim::Int.name());
    let k = syms.intern("k");
    let mut out = Vec::new();
    for fs in shapes.iter().filter(|fs| !fs.is_empty() && fs.len() <= 26) {
        let generics = capitals(syms, fs.len());
        let fields: Vec<Sym> = fs.iter().map(|f| syms.intern(f)).collect();
        let record = TyForm::Record(
            (fields.iter().enumerate())
                .map(|(i, f)| (*f, TyForm::Param(i)))
                .collect(),
        );
        let param =
            |name: Sym, ty: Option<TyForm>| crate::synth::made_param(name, ty, name == this, span);
        let method =
            |getter: bool, name: Sym, params: Vec<ParamForm>, ret: TyForm, body: SynthBody| {
                FnForm {
                    value_params: Vec::new(),
                    name,
                    public: false,
                    attrs: match getter {
                        true => vec![AttrForm {
                            attr: Decorator::Get,
                            node: None,
                        }],
                        false => Vec::new(),
                    },
                    generics: Vec::new(),
                    bounds: Vec::new(),
                    field_bounds: Vec::new(),
                    params,
                    ret: Some(ret),
                    yields: false,
                    lends: None,
                    uses: Vec::new(),
                    body: BodyForm::Synth(body),
                    span,
                }
            };
        let methods = vec![
            method(
                true,
                count,
                Vec::new(),
                TyForm::Named(int, Vec::new()),
                SynthBody::ProductCount { count, n: fs.len() },
            ),
            method(
                false,
                nth,
                vec![param(k, Some(TyForm::Named(int, Vec::new())))],
                record.clone(),
                SynthBody::ProductNth {
                    nth,
                    count,
                    fields: fields.clone(),
                },
            ),
            method(
                true,
                ord,
                vec![param(this, None)],
                TyForm::Named(int, Vec::new()),
                SynthBody::ProductOrd {
                    ord,
                    count,
                    fields: fields.clone(),
                },
            ),
        ];
        // `impl<A: tr, ..> tr for (lo: A, ..)`.
        let imp = |tr: Sym, methods: Vec<FnForm>| ImplForm {
            attrs: Vec::new(),
            generics: generics.clone(),
            field_bounds: Vec::new(),
            bounds: (generics.iter())
                .map(|g| BoundForm::of(*g, TyForm::Named(tr, Vec::new())))
                .collect(),
            trait_: Some(TyForm::Named(tr, Vec::new())),
            self_ty: record.clone(),
            assoc: Vec::new(),
            methods,
            lets: Vec::new(),
            derived: false,
            trait_home: None,
            span,
        };
        // A record of ordered domains is ordered, as a tuple of them is (R04.2.31).
        if let Some(o) = &p.order {
            let o = *o;
            out.push((name(fs), imp(o, Vec::new())));
        }
        out.push((name(fs), imp(tr, methods)));
    }
    out
}

/// The record shapes, row bounds and `without` forms a scope writes, each sorted, and the
/// variadic fns it declares, whose calls write shapes.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Records {
    pub shapes: Vec<Vec<String>>,
    pub rows: Vec<Vec<String>>,
    pub forms: Vec<Form>,
    pub variadics: Vec<(String, Vec<String>)>,
}

cpl_persist::persist!(Records {
    shapes,
    rows,
    forms,
    variadics,
});

impl Records {
    /// What `per`, each module's writing, adds to `base`: the shapes, rows and forms `base` has
    /// not, the shapes a `without` makes of a record included (R02.5.2, R08.4.1).
    pub fn past(base: &Records, per: &[&Written]) -> Records {
        let forms: Vec<Form> = (per.iter().flat_map(|w| w.forms.iter().cloned()))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|f| base.forms.binary_search(f).is_err())
            .collect();
        let mut all_forms = base.forms.clone();
        all_forms.extend(forms.iter().cloned());
        all_forms.sort();
        let written: BTreeSet<Vec<String>> =
            per.iter().flat_map(|w| w.shapes.iter().cloned()).collect();
        let known: Vec<Vec<String>> = base.shapes.iter().chain(&written).cloned().collect();
        let made = derived(&all_forms, &known);
        let shapes = (written.into_iter().chain(made))
            .filter(|s| base.shapes.binary_search(s).is_err())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let rows = (per.iter().flat_map(|w| w.rows.iter().cloned()))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|r| base.rows.binary_search(r).is_err())
            .collect();
        Records {
            shapes,
            rows,
            forms,
            variadics: Vec::new(),
        }
    }

    /// `self` and `more`, each sorted.
    pub fn and(&self, more: &Records) -> Records {
        let join = |a: &[Vec<String>], b: &[Vec<String>]| {
            let mut v: Vec<Vec<String>> = a.iter().chain(b).cloned().collect();
            v.sort();
            v
        };
        let mut forms: Vec<Form> = self.forms.iter().chain(&more.forms).cloned().collect();
        forms.sort();
        Records {
            shapes: join(&self.shapes, &more.shapes),
            rows: join(&self.rows, &more.rows),
            forms,
            variadics: self
                .variadics
                .iter()
                .chain(&more.variadics)
                .cloned()
                .collect(),
        }
    }

    /// The core's declarations these are: each shape's struct, each row bound's trait and each
    /// `without` form's trait, each its own item of the core (`at`'s module and file) named by
    /// its content (`(lo:, hi:)`), so its id is the same whatever else is written (items.md 2c).
    pub fn made(&self, at: &cpl_base::ids::ItemId, syms: &mut Syms) -> Vec<Made> {
        use crate::decls::forms::Form as Decl;
        let span = Span::new(0, 0);
        let structs = structs(&self.shapes, syms, span).into_iter();
        let mut fs: Vec<(Sym, Decl)> = structs.map(|s| (s.name, Decl::Struct(s))).collect();
        let traits = (row_traits(&self.rows, syms, span).into_iter()).chain(without_traits(
            &self.forms,
            syms,
            span,
        ));
        fs.extend(traits.map(|t| (t.name, Decl::Trait(t))));
        // A shape's struct is `record_item(at, shape)`.
        let item = |name: Sym| cpl_base::ids::ItemId {
            name: syms.text(name).into(),
            nth: 0,
            ..at.clone()
        };
        fs.into_iter().map(|(n, f)| (item(n), f)).collect()
    }
}

/// A declaration the core makes, and the item it is.
pub type Made = (cpl_base::ids::ItemId, crate::decls::forms::Form);

impl cpl_base::show::Show for Records {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("shapes", self.shapes.len());
        out.count("row bounds", self.rows.len());
        out.count("forms", self.forms.len());
        out.count("variadics", self.variadics.len());
    }
}

/// Each record shape std writes, with the std modules writing it: a program has a core record's
/// impls only when it loads one of them or writes the shape itself (R02.5.2).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ShapeWriters {
    pub by_shape: std::collections::BTreeMap<Vec<String>, Vec<String>>,
}

cpl_persist::persist!(ShapeWriters { by_shape });

impl cpl_base::show::Show for ShapeWriters {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("shapes", self.by_shape.len());
    }
}
