//! Types as written turned into types: names looked up in a module's view, aliases expanded,
//! a struct's left-off arguments filled from its defaults, and a set for each fn type. Every
//! written type and every form decls makes reaches one conversion, keyed by `Sym`.
use super::forms::TyForm;
use super::*;
use crate::ops::{bin_intr, fold, un_intr};
use crate::views::{Names, RoleStructs, Shapes, Texts, TypeTables};
use cpl_base::ids::{ItemId, SourceId};
use cpl_base::unbuilt::Unbuilt;
use cpl_syntax::ast::{self as next, AstNode, Expr, GenericArg, Type};
use cpl_syntax::literal::int_value;
use cpl_syntax::ops::BinOp;
use cpl_syntax::tree::SyntaxToken;
use cpl_syntax::TokenKind;
use cpl_ty::ty::{Cause, ConstArg, End};

/// A body's axis and range types the checker gave, by item-relative span.
pub(super) type Axes = HashMap<cpl_diag::Span, Ty>;
mod axis;
mod konst;
mod said;
mod scope;
mod tables;

pub(super) use said::{items_said, said_ty, unbuilt};
use said::{type_arg_count, unknown};
pub use tables::top_type;

pub use axis::static_axis;
use axis::static_range;
pub(super) use konst::const_int;
pub use konst::literal_int;
pub(super) use scope::see_aliases;
pub use scope::{BodyScope, TypeName, TypeNames};

/// The struct of `s`'s name with `n` type parameters, else `s` (R02.11.4).
pub(crate) fn by_arity(
    arity: &HashMap<StructId, Vec<(StructId, usize)>>,
    s: StructId,
    n: usize,
) -> StructId {
    (arity.get(&s).into_iter().flatten())
        .find(|(_, k)| *k == n)
        .map_or(s, |(o, _)| *o)
}

/// The record struct whose fields are named `fields`, in that order.
pub(crate) fn record_of(
    records: &HashMap<Vec<String>, StructId>,
    syms: &Syms,
    fields: &[Sym],
) -> Option<StructId> {
    let names: Vec<String> = fields.iter().map(|f| syms.text(*f).to_string()).collect();
    records.get(&names).copied()
}

/// Record `s`'s field names, or `None` when `s` is not a record.
pub(crate) fn fields_of_record(
    records: &HashMap<Vec<String>, StructId>,
    syms: &Syms,
    s: StructId,
) -> Option<Vec<Sym>> {
    let (names, _) = records.iter().find(|(_, id)| **id == s)?;
    names.iter().map(|n| syms.get(n)).collect()
}

/// Type arguments written but left off the end take their defaults, which may name the
/// arguments before them (R08.2.5).
pub(crate) fn fill_defaults(defaults: Option<&Vec<Option<Ty>>>, a: &mut Vec<Ty>) {
    let Some(ds) = defaults else { return };
    while a.len() < ds.len() {
        let Some(t) = &ds[a.len()] else { break };
        let t = Subst { tys: a, sets: &[] }.ty(t);
        a.push(t);
    }
}

/// A `without` met over a parameter: the parameter, the form, the added fields' types.
pub(super) type Row = (usize, crate::records::Form, Vec<Ty>);

/// The domains a type may name where it is written: the body's own, over the program's
/// top-level ones, each read by name.
#[derive(Clone, Copy)]
pub struct Doms<'a> {
    pub own: &'a HashMap<Sym, Ty>,
    pub top: Option<&'a dyn crate::views::DomFacts>,
}

impl<'a> Doms<'a> {
    /// The domains `own` alone holds.
    pub fn of(own: &'a HashMap<Sym, Ty>) -> Doms<'a> {
        Doms { own, top: None }
    }
    /// The domain named `s`: the body's own first.
    pub fn get(&self, s: &Sym) -> Option<&'a Ty> {
        (self.own.get(s)).or_else(|| self.top.and_then(|t| t.top_dom(*s)))
    }
}

#[derive(Clone)]
pub(super) struct TyCx<'a> {
    /// What a name means where the type is written.
    pub(super) names: &'a dyn Fn(Sym) -> Option<Named>,
    /// The signatures' tables, each read by key.
    pub(super) env: &'a dyn TypeTables,
    /// The names' ids, for the names the type writes.
    pub(super) syms: &'a dyn crate::sym::SymLookup,
    /// Where the item being converted starts in the source, when known: its spans count from it.
    pub(super) item: Option<ItemId>,
    pub(super) generics: &'a [Sym],
    /// The signature's own generics, where an alias's expansion names them by position.
    pub(super) outer: &'a [Sym],
    /// What the generics stand for, when converting an alias's type.
    pub(super) args: Option<&'a [Ty]>,
    /// The aliases being expanded, to report one that names itself.
    pub(super) expanding: Vec<AliasId>,
    /// The types a body declares by name: its domains, and its ranges with run-time ends.
    pub(super) doms: Doms<'a>,
    /// `t.Pre`: a domain a binding in scope owns, found through that binding, not by spelling.
    pub(super) scoped: &'a dyn Fn(&str) -> Option<Ty>,
    /// `Self` of the trait or impl being converted, for a form's [`TyForm::SelfTy`].
    pub(super) self_ty: Option<Ty>,
    /// The name `Self`, where a struct's or inherent impl's signature writes it for `self_ty`.
    pub(super) self_name: Option<Sym>,
    /// Each `(to: X, ..R without (u, v))` met over a row-bound parameter `R`: its index, its form
    /// and the added fields' types, for the bound it puts on `R` (R08.4.1).
    pub(super) rows: Option<&'a std::cell::RefCell<Vec<Row>>>,
    /// When converting a result type: the next result slot.
    pub(super) ret_slots: Option<usize>,
    /// Next implicit set parameter; `None` where a fn type may not appear bare.
    pub(super) next_set: Option<usize>,
    /// In a body: the type the checker gave each axis or range type with run-time ends, by its
    /// item-relative span, read in place of converting it.
    pub(super) axes: Option<&'a HashMap<cpl_diag::Span, Ty>>,
    /// Where a signature keeps its ranges that end at top-level `let`s; `None` where none may.
    pub(super) top_ranges: Option<&'a std::cell::RefCell<Vec<TopRange>>>,
    /// The impl parameter a whole `_..=_` trait argument stands for, while its trait is read
    /// (R08.4.5).
    pub(super) any_range: Option<usize>,
    /// Where a name the type writes names a struct or a domain, item-relative, for the editor;
    /// `None` where nothing records.
    pub(super) seen: Option<&'a std::cell::RefCell<TypeNames>>,
}

/// The set for one function type written here: a parameter of the signature, a result slot, or a
/// placeholder the checker replaces in a body.
pub(super) fn slot(cx: &mut TyCx) -> SetTy {
    match (&mut cx.next_set, &mut cx.ret_slots) {
        (Some(n), _) => {
            *n += 1;
            SetTy::Param(*n - 1)
        }
        (None, Some(k)) => {
            *k += 1;
            SetTy::RetSlot(*k - 1)
        }
        (None, None) => SetTy::Open,
    }
}

pub(super) fn alias(
    cx: &mut TyCx,
    id: AliasId,
    name: &str,
    a: Vec<Ty>,
    errors: &mut Vec<Msg>,
) -> Ty {
    let env = cx.env;
    let decl = env.alias(id);
    if a.len() != decl.generics.len() {
        let (takes, found) = (decl.generics.len(), a.len());
        return type_arg_count(cx.item.as_ref(), name, takes, found, errors);
    }
    // An alias defined by itself is E0323 where it is declared (`alias_cycle`).
    if cx.expanding.contains(&id) {
        return Ty::Error(Cause::Pending);
    }
    let mut expanding = cx.expanding.clone();
    expanding.push(id);
    let none = HashMap::new();
    let mut inner = TyCx {
        axes: None,
        names: &|n: Sym| decl.names.get(&n).copied(),
        env,
        syms: cx.syms,
        // What is wrong in the alias's own type is said there, not at each use of it.
        item: Some(decl.at.item.clone()),
        generics: &decl.generics,
        outer: cx.outer,
        args: Some(&a),
        expanding,
        doms: if decl.program {
            cx.doms
        } else {
            Doms::of(&none)
        },
        scoped: if decl.program { cx.scoped } else { &unscoped },
        self_ty: None,
        self_name: None,
        rows: cx.rows,
        ret_slots: cx.ret_slots,
        next_set: cx.next_set,
        top_ranges: cx.top_ranges,
        any_range: None,
        seen: None,
    };
    let t = conv(&mut inner, &decl.ty, errors);
    (cx.ret_slots, cx.next_set) = (inner.ret_slots, inner.next_set);
    t
}

/// `Seq<T>` written where a trait is wanted; an error said with no place is placed at it.
pub(super) fn trait_ref(cx: &mut TyCx, t: &TyForm, errors: &mut Vec<Msg>) -> Option<TraitRef> {
    let from = errors.len();
    let r = trait_ref_unplaced(cx, t, errors);
    if let TyForm::Written(w) = t {
        place(cx, w.syntax().span(), &mut errors[from..]);
    }
    r
}

fn trait_ref_unplaced(cx: &mut TyCx, t: &TyForm, errors: &mut Vec<Msg>) -> Option<TraitRef> {
    match t {
        TyForm::Named(n, args) => {
            let tr = trait_named(cx, Some(*n), cx.syms.text(*n).to_string(), errors)?;
            let args = args.iter().map(|a| conv_form(cx, a, errors)).collect();
            Some(TraitRef { tr, args })
        }
        TyForm::Written(Type::Path(p)) => {
            let text = path_text(p);
            let tr = trait_named(cx, cx.syms.get(&text), text, errors)?;
            let args = generic_args(p)
                .iter()
                .map(|a| conv_arg(cx, a, errors))
                .collect();
            Some(TraitRef { tr, args })
        }
        // `(u: V, w: W, ..)`: the core trait of that row, over the field types (R08.4.1).
        TyForm::Written(Type::Record(r)) if r.fields().any(|f| f.is_rest() && f.ty().is_none()) => {
            let fs: Vec<next::RecordTypeField> = r.fields().filter(|f| !f.is_rest()).collect();
            let names: Vec<String> = (fs.iter())
                .map(|f| f.name().map_or(String::new(), |n| n.text().to_string()))
                .collect();
            let row = cx.syms.get(&crate::records::row_name(&names));
            let Some(Named::Trait(tr)) = row.and_then(|s| (cx.names)(s)) else {
                errors.push(Unbuilt::BoundNotNamed.into());
                return None;
            };
            let args = (fs.iter())
                .map(|f| match f.ty() {
                    Some(t) => conv(cx, &t, errors),
                    None => Ty::Error(said::items_unread(cx.item.as_ref(), f.syntax().span())),
                })
                .collect();
            Some(TraitRef { tr, args })
        }
        _ => {
            errors.push(Unbuilt::BoundNotNamed.into());
            None
        }
    }
}

fn trait_named(cx: &TyCx, n: Option<Sym>, text: String, errors: &mut Vec<Msg>) -> Option<TraitId> {
    match n.and_then(|n| (cx.names)(n)) {
        Some(Named::Trait(tr)) => Some(tr),
        _ => {
            errors.push(Msg::verdict(
                cpl_diag::codes::UNKNOWN_TYPE,
                format!("unknown trait `{text}`"),
            ));
            None
        }
    }
}

/// A range type with an end naming a value the program's top level binds, as written, and that
/// value: a struct field's layout is fixed before input is read, so no field is bounded by one
/// (R03.1.3).
pub(super) fn input_bound(t: &Type, values: &[TopValue], syms: &Syms) -> Option<(String, String)> {
    match t {
        Type::Range(r) => {
            let n = (r.syntax().descendants())
                .filter_map(next::NameRef::cast)
                .filter_map(|n| n.ident())
                .find(|n| (syms.get(n.text())).is_some_and(|s| top_value(values, s).is_some()))?;
            Some((r.syntax().text().trim().to_string(), n.text().to_string()))
        }
        Type::Tuple(ts) => ts
            .elems()
            .iter()
            .find_map(|(_, t)| input_bound(t, values, syms)),
        Type::Optional(o) => input_bound(&o.inner()?, values, syms),
        _ => None,
    }
}

impl Decls {
    /// Whether a single capital an impl header writes in module `m` names a type there, an
    /// item or a top-level domain, rather than declaring a parameter (R02.10.4): under
    /// `domain V`, `impl Next<V> for Chain` is for that domain.
    pub(super) fn type_names(&self, m: ModId) -> impl Fn(Sym) -> bool + 'static {
        let (view, doms) = (self.views[m.0].clone(), self.doms_in(m));
        move |n| view.get(&n).is_some() || doms.contains_key(&n)
    }
}

/// The single capitals a type writes that name nothing: an impl header's undeclared type
/// parameters (R02.10.4), where `named` (`Decls::type_names`) says what names a type.
pub(crate) fn unnamed(t: &Type, named: &dyn Fn(Sym) -> bool, syms: &mut Syms, out: &mut Vec<Sym>) {
    let mut all = Vec::new();
    names_in(t, &mut all);
    for n in all {
        if n.len() == 1 && n.chars().all(|c| c.is_ascii_uppercase()) {
            let s = syms.intern(&n);
            if !named(s) && !out.contains(&s) {
                out.push(s);
            }
        }
    }
}

/// Every bare name (no type arguments) a type writes, in order.
pub(crate) fn names_in(t: &Type, out: &mut Vec<String>) {
    match t {
        Type::Path(p) => {
            let args = generic_args(p);
            if args.is_empty() {
                out.push(path_text(p));
            }
            for a in &args {
                if let GenericArg::Type(t) = a {
                    names_in(t, out);
                }
            }
        }
        Type::Optional(o) => o.inner().iter().for_each(|i| names_in(i, out)),
        Type::Tuple(ts) => ts.elems().iter().for_each(|(_, t)| names_in(t, out)),
        Type::Array(a) => {
            for d in a.dims().iter().flat_map(|d| d.args().collect::<Vec<_>>()) {
                if let GenericArg::Type(t) = d {
                    names_in(&t, out);
                }
            }
            a.elem().iter().for_each(|e| names_in(e, out));
        }
        Type::Fn(f) => {
            f.param().iter().for_each(|p| names_in(p, out));
            f.ret()
                .and_then(|r| r.ty())
                .iter()
                .for_each(|r| names_in(r, out));
        }
        _ => {}
    }
}

/// A type written among `Self, A, B..` re-read among `A, B..`.
pub(super) fn shift_down(t: &Ty) -> Ty {
    let tys: Vec<Ty> = std::iter::once(Ty::Error(Cause::Pending))
        .chain((0..64).map(Ty::Param))
        .collect();
    Subst {
        tys: &tys,
        sets: &[],
    }
    .ty(t)
}

/// A core type written by its name.
pub fn prim_type(n: &str) -> Option<Ty> {
    cpl_ty::prim::Prim::named(n).map(Ty::of_prim)
}

/// Each core type by its name, for a first layer's tables.
pub(super) fn core_types(syms: &mut Syms) -> HashMap<Sym, CoreType> {
    let mut out: HashMap<Sym, CoreType> = (cpl_ty::prim::Prim::ALL.into_iter())
        .map(|p| (syms.intern(p.name()), CoreType::Prim(p)))
        .collect();
    out.insert(syms.intern(cpl_ty::prim::RAW), CoreType::Raw);
    out
}

/// A type decls makes or reads as a form.
pub(super) fn conv_form(cx: &mut TyCx, t: &TyForm, errors: &mut Vec<Msg>) -> Ty {
    match t {
        TyForm::Written(t) => conv(cx, t, errors),
        TyForm::Param(i) => param(cx, *i),
        TyForm::SelfTy => cx.self_ty.clone().unwrap_or_else(|| {
            said_ty(
                cx.item.as_ref(),
                errors,
                Msg::internal("`Self` outside a trait or impl"),
            )
        }),
        TyForm::SelfAssoc(a) => {
            let s = cx.syms.get(&format!("Self.{}", cx.syms.text(*a)));
            match s.and_then(|s| cx.generics.iter().position(|g| *g == s)) {
                Some(i) => param(cx, i),
                None => said_ty(
                    cx.item.as_ref(),
                    errors,
                    Msg::internal("`Self.R` outside its trait"),
                ),
            }
        }
        TyForm::Named(n, args) => {
            let a = (args.iter())
                .map(|x| match x {
                    TyForm::Written(t) => conv_targ(cx, t, errors),
                    x => conv_form(cx, x, errors),
                })
                .collect();
            named(cx, *n, a, errors)
        }
        TyForm::Record(fs) => {
            let names: Vec<Sym> = fs.iter().map(|(n, _)| *n).collect();
            let Some(d) = cx.env.record(&names) else {
                return unbuilt(cx.item.as_ref(), "Record", errors);
            };
            let a = fs.iter().map(|(_, t)| conv_form(cx, t, errors)).collect();
            Ty::Struct(d, a, Vec::new())
        }
    }
}

fn param(cx: &TyCx, i: usize) -> Ty {
    cx.args.map_or(Ty::Param(i), |a| a[i].clone())
}

/// `t` as a type; an error said with no place is placed at `t`, the innermost type it is about.
pub(super) fn conv(cx: &mut TyCx, t: &Type, errors: &mut Vec<Msg>) -> Ty {
    let from = errors.len();
    let ty = conv_unplaced(cx, t, errors);
    place(cx, t.syntax().span(), &mut errors[from..]);
    ty
}

/// Places each error of `errors` said with no place at `span` in `cx`'s item.
fn place(cx: &TyCx, span: cpl_diag::Span, errors: &mut [Msg]) {
    if let Some(item) = cx.item.as_ref() {
        for e in errors.iter_mut().filter(|e| e.at.is_none()) {
            e.at = Some(item.at(span));
        }
    }
}

fn conv_unplaced(cx: &mut TyCx, t: &Type, errors: &mut Vec<Msg>) -> Ty {
    if let Some(given) = cx.axes.and_then(|a| a.get(&t.syntax().span())) {
        return given.clone();
    }
    // A type the parser could not read is the error type: the parser said why, once.
    if t.syntax().is_unread() {
        return Ty::Error(said::items_unread(cx.item.as_ref(), t.syntax().span()));
    }
    match t {
        Type::Path(p) => {
            let segs: Vec<SyntaxToken> = p.segments().collect();
            let a = generic_args(p)
                .iter()
                .map(|x| conv_arg(cx, x, errors))
                .collect();
            conv_path(cx, &segs, a, errors)
        }
        Type::Tuple(ts) => {
            let elems = ts.elems();
            if elems.is_empty() {
                return Ty::Unit;
            }
            if ts.is_grouping() {
                return conv(cx, &elems[0].1, errors);
            }
            // `(A, B)` is the `@role(tuple)` struct with two fields.
            let Some(d) = cx.env.tuple(elems.len()) else {
                return unbuilt(cx.item.as_ref(), "Tuple", errors);
            };
            let a = (elems.iter())
                .map(|(m, x)| match m {
                    true => unbuilt(cx.item.as_ref(), "Mut", errors),
                    false => conv(cx, x, errors),
                })
                .collect();
            let sets = (0..cx.env.n_sets(d)).map(|_| slot(cx)).collect();
            Ty::Struct(d, a, sets)
        }
        Type::Record(r) => conv_record(cx, r, errors),
        // `?T` is the struct filling the `option` role.
        Type::Optional(o) => match (cx.env.role_struct(Role::Option), o.inner()) {
            (_, _) if o.is_mut() => unbuilt(cx.item.as_ref(), "Mut", errors),
            (Some(d), Some(inner)) => Ty::Struct(d, vec![conv(cx, &inner, errors)], Vec::new()),
            (None, _) => unbuilt(
                cx.item.as_ref(),
                "`?T` with no `@role(option)` struct",
                errors,
            ),
            (Some(_), None) => Ty::Error(said::items_unread(cx.item.as_ref(), o.syntax().span())),
        },
        Type::Range(r) => match r.expr() {
            Some(Expr::Range(re)) => conv_range(cx, &re, errors),
            Some(_) => unbuilt(cx.item.as_ref(), "Value", errors),
            None => Ty::Error(said::items_unread(cx.item.as_ref(), r.syntax().span())),
        },
        Type::Array(a) => conv_array(cx, a, errors),
        Type::Fn(f) => super::fn_ty::conv_fn(cx, f, errors),
        Type::TypeOf(o) => item_of(cx, o, errors),
        Type::DomainBinder(b) => (b.name().and_then(|n| cx.syms.get(n.text())))
            .and_then(|s| cx.doms.get(&s).cloned())
            .unwrap_or(Ty::Error(Cause::Pending)),
        // A result's `_`, filled in once its struct's domain parameters are known (R02.9.3).
        Type::Infer(_) if cx.ret_slots.is_some() => Ty::Hole,
        Type::Infer(_) => unbuilt(cx.item.as_ref(), "Value", errors),
        Type::Alphabet(_) => unbuilt(cx.item.as_ref(), "Alphabet", errors),
        Type::Literal(l) => match crate::lit_union::union_of(l).and_then(|u| cx.syms.get(&u.0)) {
            Some(n) => named(cx, n, Vec::new(), errors),
            None => unbuilt(cx.item.as_ref(), "Value", errors),
        },
    }
}

/// `Mod(p)`: a type taking values, which a `type` declaration makes where it is written, not
/// above the program (R11.1.1, R03.5.1). `Str(len: 1..=n)`'s labelled refinement is not one.
pub fn takes_values(t: &Type) -> bool {
    let Type::Path(p) = t else {
        return false;
    };
    p.args()
        .is_some_and(|l| l.args().all(|a| a.label().is_none()))
}

/// A type argument: a type, or a constant (R08.2.4).
fn conv_arg(cx: &mut TyCx, a: &GenericArg, errors: &mut Vec<Msg>) -> Ty {
    match a {
        GenericArg::Type(t) => conv_targ(cx, t, errors),
        // `D` of `impl Show for Bitset<D: Show>`, its bounds read with the impl's.
        GenericArg::Param(p) if !p.is_const() => {
            let s = p.name().and_then(|n| cx.syms.get(n.text()));
            match s.and_then(|s| cx.generics.iter().position(|g| *g == s)) {
                Some(i) => param(cx, i),
                None => unbuilt(cx.item.as_ref(), "GenericParam", errors),
            }
        }
        GenericArg::Param(_) => unbuilt(cx.item.as_ref(), "GenericParam", errors),
    }
}

/// A type argument: a literal (`Mod<998_244_353>`) is that constant, and a `const`'s name
/// (`Mod<P1>`) or a constant expression (`Mod<1e9 + 7>`) is where it is written, for check to
/// work out once (decision 688). A value read as the program runs is not a constant.
fn conv_targ(cx: &mut TyCx, t: &Type, errors: &mut Vec<Msg>) -> Ty {
    let konst = |s: Option<Sym>| matches!(s.and_then(|s| (cx.names)(s)), Some(Named::Const(_)));
    let run_time = |s: Option<Sym>| {
        s.is_some_and(|s| {
            !cx.generics.contains(&s) && (cx.names)(s).is_none() && cx.env.top_value(s).is_some()
        })
    };
    match t {
        Type::Literal(l) => {
            if let Some(k) = int_literal(l) {
                return Ty::Const(ConstArg::Int(k));
            }
        }
        Type::Path(p) if p.generic_args().is_none() => {
            if let [seg] = &p.segments().collect::<Vec<_>>()[..] {
                let s = cx.syms.get(seg.text());
                if let Some(Named::Const(c)) = s.and_then(|s| (cx.names)(s)) {
                    scope::see_value(cx, seg, scope::TypeName::Const(c));
                    let k = cx.env.konst(c);
                    return Ty::Const(ConstArg::At(k.item.at(k.init.syntax().span())));
                }
                if run_time(s) {
                    return said_ty(
                        cx.item.as_ref(),
                        errors,
                        at(cx.item.as_ref(), seg.span(), run_time_value(seg.text())),
                    );
                }
            }
        }
        // `Mod<1e9 + 7>`: the expression, when each name it reads is a `const`.
        Type::Range(r) => match r.expr() {
            Some(Expr::Range(_)) | None => {}
            Some(e) => {
                let names =
                    (e.syntax().descendants().filter_map(Expr::cast)).filter_map(|e| match e {
                        Expr::Name(n) => n.ident(),
                        _ => None,
                    });
                for n in names {
                    let s = cx.syms.get(n.text());
                    if konst(s) {
                        continue;
                    }
                    let m = if run_time(s) {
                        run_time_value(n.text())
                    } else {
                        let text = format!(
                            "`{}` is not a `const`, so it can't be in a type's value argument",
                            n.text()
                        );
                        Msg::verdict(cpl_diag::codes::TYPE_MISMATCH, text)
                    };
                    return said_ty(cx.item.as_ref(), errors, at(cx.item.as_ref(), n.span(), m));
                }
                return match &cx.item {
                    Some(i) => Ty::Const(ConstArg::At(i.at(e.syntax().span()))),
                    None => unbuilt(
                        cx.item.as_ref(),
                        "constant type argument outside an item",
                        errors,
                    ),
                };
            }
        },
        _ => {}
    }
    conv(cx, t, errors)
}

/// `Mod<p>` with `p` a value the top level reads as the program runs: a type's value argument
/// is a constant, and a modulus read from input is a type of its own (decision 232).
fn run_time_value(p: &str) -> Msg {
    let text = format!(
        "`{p}` is read as the program runs, so it is not a constant and can't be a type's value argument; for a modulus read from input write `type Z = Mod({p})`"
    );
    Msg::verdict(cpl_diag::codes::TYPE_MISMATCH, text)
}

/// The integer a type argument written as one literal is (`998_244_353`).
fn int_literal(l: &next::LiteralType) -> Option<i64> {
    let [t] = &l.literals().collect::<Vec<_>>()[..] else {
        return None;
    };
    (t.kind() == TokenKind::Int)
        .then(|| i64::try_from(int_value(t.text())?).ok())
        .flatten()
}

fn at(item: Option<&ItemId>, span: cpl_diag::Span, m: Msg) -> Msg {
    match item {
        Some(i) => Msg::at(i.at(span), m),
        None => m,
    }
}

pub(crate) fn generic_args(p: &next::PathType) -> Vec<GenericArg> {
    p.generic_args()
        .map(|a| a.args().collect())
        .unwrap_or_default()
}

pub(crate) fn path_text(p: &next::PathType) -> String {
    p.segments()
        .map(|s| s.text().to_string())
        .collect::<Vec<_>>()
        .join(".")
}

/// `D.m`, `T`, `Alias`, `Int`, `Struct<..>`.
fn conv_path(cx: &mut TyCx, segs: &[SyntaxToken], a: Vec<Ty>, errors: &mut Vec<Msg>) -> Ty {
    // `D.m`: the `@member(m)` struct at `D`, as `D.cuts` is `Cut<D>`.
    if let [base @ .., m] = segs {
        if !base.is_empty() {
            if let Some(id) = cx.syms.get(m.text()).and_then(|m| cx.env.member(m)) {
                scope::see_value(cx, m, scope::TypeName::Struct(id));
                let base = conv_path(cx, base, Vec::new(), errors);
                let sets = (0..cx.env.n_sets(id)).map(|_| slot(cx)).collect();
                return Ty::Struct(id, vec![base], sets);
            }
        }
    }
    let text = segs.iter().map(|s| s.text()).collect::<Vec<_>>().join(".");
    // `G.Arc` of a parameter none of whose bounds gives it `Arc`: a generic body is checked
    // against its declared bounds alone, never per instance (R08.1.9).
    if let [p, m] = segs {
        let param = |t: &str| cx.syms.get(t).is_some_and(|n| cx.generics.contains(&n));
        if param(p.text()) && !param(&text) {
            let span = p.span();
            let (p, m) = (p.text(), m.text());
            let msg = Msg::verdict(
                cpl_diag::codes::UNKNOWN_TYPE,
                format!(
                    "unknown type `{text}`: no bound on `{p}` declares `type {m}`, so declare one where `{p}` is a parameter (`{p}: Trait` with `type {m}`) (R08.1.9)"
                ),
            );
            return said_ty(cx.item.as_ref(), errors, at(cx.item.as_ref(), span, msg));
        }
    }
    match cx.syms.get(&text) {
        Some(n) => {
            scope::see(cx, segs, n);
            named(cx, n, a, errors)
        }
        // `t.Pre`: a domain the binding `t` owns, which no declaration names (R02.9.3).
        None => (cx.scoped)(&text).unwrap_or_else(|| unknown(cx.item.as_ref(), &text, errors)),
    }
}

/// The type a resolved name gives with its arguments: a parameter, an alias, a domain, a core
/// type or a struct.
pub(super) fn named(cx: &mut TyCx, n: Sym, mut a: Vec<Ty>, errors: &mut Vec<Msg>) -> Ty {
    if let Some(i) = cx.generics.iter().position(|g| *g == n) {
        return param(cx, i);
    }
    // `Self` in a struct's or impl's own signatures: the type they declare, at its own params.
    if let Some(t) = (cx.self_ty.as_ref()).filter(|_| a.is_empty() && cx.self_name == Some(n)) {
        return t.clone();
    }
    // A domain the module declares shadows a prelude alias of its name (R11.2.3).
    if let Some(t) = cx.doms.get(&n).cloned() {
        return t;
    }
    let found = (cx.names)(n);
    if let Some(Named::Alias(id)) = found {
        let syms = cx.syms;
        return alias(cx, id, syms.text(n), a, errors);
    }
    if let Some(t) = (cx.scoped)(cx.syms.text(n)) {
        return t;
    }
    match cx.env.core_type(n) {
        Some(CoreType::Prim(_)) if !a.is_empty() => {
            return type_arg_count(cx.item.as_ref(), cx.syms.text(n), 0, a.len(), errors)
        }
        Some(CoreType::Prim(p)) => return Ty::of_prim(p),
        Some(CoreType::Raw) if a.len() == 1 => return Ty::Raw(Box::new(a.remove(0))),
        _ => {}
    }
    match found {
        // Set arguments of a struct named in a signature are fresh parameters.
        Some(Named::Struct(d)) => {
            let (d, mut a) = struct_args(cx.env, d, a);
            // A value's own domain is left out: an impl over it names it, a result makes it.
            for (k, name, made) in cx.env.owned_params(d) {
                if a.len() != k {
                    continue;
                }
                let sym = cx.syms.get(name);
                let named = cx.generics.iter().position(|g| Some(*g) == sym);
                a.push(match named {
                    Some(i) => param(cx, i),
                    None if cx.ret_slots.is_some() => made,
                    None => {
                        said_ty(cx.item.as_ref(), errors, Msg::verdict(
                            cpl_diag::codes::WRONG_ARG_COUNT,
                            format!("each value owns its domain `{name}`, so only a result or an impl over it leaves it out"),
                        ))
                    }
                });
            }
            // `List` with no `<T>` names no type, as `List<Int, Int>` names none.
            if a.len() != cx.env.n_params(d) {
                return type_arg_count(
                    cx.item.as_ref(),
                    cx.syms.text(n),
                    cx.env.n_params(d),
                    a.len(),
                    errors,
                );
            }
            errors.extend(targ_kinds(cx.syms.text(n), cx.env.value_params(d), &a));
            let sets = (0..cx.env.n_sets(d)).map(|_| slot(cx)).collect();
            Ty::Struct(d, a, sets)
        }
        _ => unknown(cx.item.as_ref(), cx.syms.text(n), errors),
    }
}

/// What is wrong with `name`'s arguments `a`, each of the kind its parameter takes: a constant
/// for a value parameter (`Mod<5>`), else a type, so `Mod<5..=5>`, a range type, is not
/// `Mod<5>` (R08.2.4).
pub fn targ_kinds(name: &str, values: &[usize], a: &[Ty]) -> Vec<Msg> {
    let mut errors = Vec::new();
    for (i, t) in a.iter().enumerate() {
        // A value's argument is a constant, or the fresh singleton domain `type Z = Mod(p)`
        // holds a runtime value in (R03.5.1).
        let value = matches!(t, Ty::Const(_)) || (values.contains(&i) && matches!(t, Ty::Dom(_)));
        if matches!(t, Ty::Error(_) | Ty::Param(_) | Ty::Var(_)) || values.contains(&i) == value {
            continue;
        }
        let text = match values.contains(&i) {
            true => format!(
                "`{name}`'s parameter {} is a value, so its argument is a constant, as in `{name}<5>`, not a type",
                i + 1
            ),
            false => format!(
                "`{name}`'s parameter {} is a type, so its argument can't be a constant",
                i + 1
            ),
        };
        errors.push(Msg::verdict(cpl_diag::codes::TYPE_MISMATCH, text));
    }
    errors
}

/// `(lo: A, hi: B)` is the record struct of those field names (R02.5.2); `(to: V, ..R without
/// (u, v))` is what `without` makes of `R`. An open row `(u: V, ..)` is only a bound.
fn conv_record(cx: &mut TyCx, r: &next::RecordType, errors: &mut Vec<Msg>) -> Ty {
    let fields: Vec<next::RecordTypeField> = r.fields().collect();
    let text = |t: Option<SyntaxToken>| t.map_or(String::new(), |t| t.text().to_string());
    if let Some(rest) = fields.iter().find(|f| f.is_rest()) {
        let Some(base) = rest.ty() else {
            return unbuilt(
                cx.item.as_ref(),
                "record row with no base after `..`",
                errors,
            );
        };
        let prefix: Vec<(String, Option<Type>)> = (fields.iter())
            .filter(|f| !f.is_rest())
            .map(|f| (text(f.name()), f.ty()))
            .collect();
        let form = (
            prefix.iter().map(|(n, _)| n.clone()).collect(),
            rest.removed()
                .into_iter()
                .map(|t| t.text().to_string())
                .collect(),
        );
        let base = conv(cx, &base, errors);
        return without(cx, &form, &prefix, base, r.syntax().span(), errors);
    }
    // `domain C` in a result is the fresh domain the fn names `C` (R02.9.3).
    let names: Vec<String> = (fields.iter())
        .map(|f| match (f.name(), f.ty()) {
            (Some(n), _) => n.text().to_string(),
            (None, Some(Type::DomainBinder(b))) => text(b.name()),
            (None, _) => String::new(),
        })
        .collect();
    let Some(d) = record_named(cx, &names) else {
        return unbuilt(cx.item.as_ref(), "Record", errors);
    };
    scope::see_fields(cx, d, &fields);
    let a = (fields.iter())
        .map(|f| match f.ty() {
            Some(x) => conv(cx, &x, errors),
            None => Ty::Error(said::items_unread(cx.item.as_ref(), f.syntax().span())),
        })
        .collect();
    Ty::Struct(d, a, Vec::new())
}

/// `lo..hi` as a type: constant ends give `Range`, an end naming a value parameter gives
/// `RangeEnds` (`0..P`, R03.5.1), and `lo..=D.m + k` a range to a domain's getter.
fn conv_range(cx: &mut TyCx, re: &next::RangeExpr, errors: &mut Vec<Msg>) -> Ty {
    let (lo, hi) = (re.lo(), re.hi());
    // `_..=_` among an impl's trait arguments: the impl's own parameter that only a range type
    // meets (R08.4.5).
    let hole = |e: &Option<Expr>| matches!(e, Some(Expr::Hole(_)));
    if let (true, true, Some(i)) = (hole(&lo), hole(&hi), cx.any_range) {
        return param(cx, i);
    }
    let lo_end = match &lo {
        Some(e) => end(cx, e),
        None => Some(End::Lit(i64::MIN + 1)),
    };
    let (hi_end, inclusive) = match &hi {
        Some(e) => (end(cx, e), re.is_inclusive()),
        None => (Some(End::Lit(i64::MAX)), true),
    };
    if let (Some(l), Some(h)) = (lo_end, hi_end) {
        let t = Ty::range_ends(l, h, inclusive);
        let unmade = matches!(
            &t,
            Ty::RangeEnds {
                lo: End::Lit(_),
                hi: End::Lit(_),
                ..
            }
        );
        if !unmade {
            return t;
        }
    }
    // `0..=V.count`: its end is the domain's, where a struct's arguments name it.
    if let Some((lo, d, m, k)) = count_end(cx, lo.as_ref(), hi.as_ref(), re.is_inclusive()) {
        if let (true, Some(m)) = (
            is_type_name(cx, &d),
            cx.syms.get(m.text()).and_then(|m| cx.env.getter(m)),
        ) {
            let d = conv_path(cx, &[d], Vec::new(), errors);
            return Ty::RangeTo(Box::new(d), m, lo, k);
        }
    }
    if let Some(at) = top_range(cx, re) {
        return Ty::RangeOf(cpl_ty::ty::RangeRef::Top(at));
    }
    let m = (var_end(cx, [lo.as_ref(), hi.as_ref()]))
        .unwrap_or_else(|| Unbuilt::RangeTypeOutsideBody.into());
    said::said_ty(cx.item.as_ref(), errors, m)
}

/// A range type's end: a constant, a value parameter of the declaration, or a value the top
/// level binds with `let` (R02.10.3).
fn end(cx: &TyCx, e: &Expr) -> Option<End> {
    if let Some(k) = const_int(cx, e) {
        return Some(End::Lit(k));
    }
    let Expr::Name(n) = e else {
        return None;
    };
    let k = n.ident()?;
    let s = cx.syms.get(k.text())?;
    if let Some(i) = cx.generics.iter().position(|g| *g == s) {
        return Some(End::Of(Box::new(param(cx, i))));
    }
    let (id, v) = cx.env.top_value(cx.syms.get(k.text())?)?;
    scope::see_value(cx, &k, scope::TypeName::Top(id));
    (!v.mutable).then_some(End::Global {
        id,
        within: v.within,
    })
}

/// A range type ending at a top-level `var`: its value may change while the type is in use, so
/// only a `let` may end one (R02.10.3).
fn var_end(cx: &TyCx, ends: [Option<&Expr>; 2]) -> Option<Msg> {
    let k = ends.into_iter().flatten().find_map(|e| match e {
        Expr::Name(n) => n.ident().filter(|k| {
            cx.syms
                .get(k.text())
                .and_then(|s| cx.env.top_value(s))
                .is_some_and(|(_, v)| v.mutable)
        }),
        _ => None,
    })?;
    let msg = format!(
        "a type can't end at `{0}`, a `var` that may change while the type is in use; declare `{0}` with `let`",
        k.text()
    );
    Some(Msg::verdict(cpl_diag::codes::RANGE_END_VAR, msg))
}

/// A signature's range whose ends read top-level `let`s (R02.10.3): where it is written, the key
/// the top level fills it by, once, after those `let`s. One reading a `var` is [`var_end`]'s.
fn top_range(cx: &TyCx, re: &next::RangeExpr) -> Option<SourceId> {
    let (item, cell) = cx.item.as_ref().zip(cx.top_ranges)?;
    let names: Vec<Sym> = (re.syntax().descendants())
        .filter_map(next::NameRef::cast)
        .filter_map(|n| n.ident())
        .map(|t| cx.syms.get(t.text()))
        .collect::<Option<_>>()?;
    let value = |s: Sym| cx.env.top_value(s).map(|(_, v)| v);
    if names.iter().any(|&s| value(s).is_some_and(|v| v.mutable)) {
        return None;
    }
    let reads: Vec<Sym> = names
        .iter()
        .copied()
        .filter(|&s| value(s).is_some())
        .collect();
    let named = |s: Sym| value(s).is_some() || (cx.names)(s).is_some();
    if reads.is_empty() || !names.iter().all(|&s| named(s)) {
        return None;
    }
    let at = item.at(re.syntax().span());
    let mut rows = cell.borrow_mut();
    if !rows.iter().any(|r| r.at == at) {
        rows.push(TopRange {
            at: at.clone(),
            range: re.clone(),
            reads,
        });
    }
    Some(at)
}

/// The integer `e` is, with each name's value from `name`.
fn const_value(e: &Expr, name: &dyn Fn(&SyntaxToken) -> Option<i64>) -> Option<i64> {
    match e {
        Expr::Literal(l) => {
            let t = l.token()?;
            match t.kind() {
                TokenKind::Int => i64::try_from(int_value(t.text())?).ok(),
                _ => None,
            }
        }
        Expr::Paren(p) => const_value(&p.inner()?, name),
        Expr::Prefix(p) => {
            let op = p.op_kind()?;
            fold(un_intr(op)?, &[const_value(&p.operand()?, name)?])
        }
        Expr::Bin(b) => {
            let (x, y) = (const_value(&b.lhs()?, name)?, const_value(&b.rhs()?, name)?);
            fold(bin_intr(b.op_kind()?)?, &[x, y])
        }
        Expr::Name(n) => name(&n.ident()?),
        _ => None,
    }
}

/// `lo..=D.m + k`: a range type with a constant start whose end is a static getter of a type
/// named `D`, give or take a constant (`0..=V.count`, `1..V.count + 1`). Gives `lo`, `D`, `m`
/// and `k`.
fn count_end(
    cx: &TyCx,
    lo: Option<&Expr>,
    hi: Option<&Expr>,
    inclusive: bool,
) -> Option<(i64, SyntaxToken, SyntaxToken, i64)> {
    fn end(cx: &TyCx, e: &Expr) -> Option<(SyntaxToken, SyntaxToken, i64)> {
        match e {
            Expr::Paren(p) => end(cx, &p.inner()?),
            Expr::Field(f) => match f.base()? {
                Expr::Name(d) => Some((d.ident()?, f.name()?, 0)),
                _ => None,
            },
            // An offset from the getter: `+ k` or `- k`.
            Expr::Bin(b) => {
                let op = b
                    .op_kind()
                    .filter(|op| matches!(op, BinOp::Add | BinOp::Sub))?;
                let j = const_int(cx, &b.rhs()?)?;
                let (d, m, k) = end(cx, &b.lhs()?)?;
                Some((d, m, fold(bin_intr(op)?, &[k, j])?))
            }
            _ => None,
        }
    }
    let lo = const_int(cx, lo?)?;
    let (d, m, k) = end(cx, hi?)?;
    let k = if inclusive { k } else { k.checked_sub(1)? };
    Some((lo, d, m, k))
}

/// `[D]T`, `[R, C]T` (one array keyed by the product, R04.2.11), `[domain S]T` (owns a fresh
/// domain), `[0..2]T` keyed by a constant range (R04.3.4).
/// A counted array axis, `[3]T`, as the range it is, `[0..3]T` (R02.8.1).
fn counted(t: &Type) -> Option<Ty> {
    match t {
        Type::Literal(l) => int_literal(l).map(|n| Ty::Range(0, n - 1)),
        _ => None,
    }
}

fn conv_array(cx: &mut TyCx, a: &next::ArrayType, errors: &mut Vec<Msg>) -> Ty {
    let dims: Vec<GenericArg> = a.dims().map(|d| d.args().collect()).unwrap_or_default();
    let Some(elem) = a.elem() else {
        return Ty::Error(said::items_unread(cx.item.as_ref(), a.syntax().span()));
    };
    let axes: Vec<Type> = (dims.iter())
        .filter_map(|d| match d {
            GenericArg::Type(t) => Some(t.clone()),
            GenericArg::Param(_) => None,
        })
        .collect();
    if axes.is_empty() || axes.len() != dims.len() {
        return unbuilt(
            cx.item.as_ref(),
            "array whose axes do not match its keys",
            errors,
        );
    }
    // `[0..2]T`: an axis over a constant range is keyed by that range type (R04.3.4).
    if let [Type::Range(r)] = &axes[..] {
        if let Some(Expr::Range(re)) = r.expr() {
            let given = cx.axes.is_some_and(|a| a.contains_key(&r.syntax().span()));
            if !given && !static_range(cx, &re) {
                return said_ty(cx.item.as_ref(), errors, Unbuilt::RangeIndexedArray.into());
            }
        }
    }
    let i = match &axes[..] {
        [i] => counted(i).unwrap_or_else(|| conv(cx, i, errors)),
        // `[R, C]T` is keyed by `(R, C)`, the `@role(tuple)` struct of its axes.
        is => {
            let Some(d) = cx.env.tuple(is.len()) else {
                return unbuilt(cx.item.as_ref(), "Tuple", errors);
            };
            let parts = is
                .iter()
                .map(|x| counted(x).unwrap_or_else(|| conv(cx, x, errors)))
                .collect();
            let sets = (0..cx.env.n_sets(d)).map(|_| slot(cx)).collect();
            Ty::Struct(d, parts, sets)
        }
    };
    let e = conv(cx, &elem, errors);
    match cx.env.role_struct(Role::Array) {
        Some(array) => Ty::Struct(array, vec![i, e], Vec::new()),
        None => said_ty(
            cx.item.as_ref(),
            errors,
            Msg::internal("`[D]T` needs the `@role(array)` struct"),
        ),
    }
}

/// `type_of(f)`: the fn item's own type, one for a generic fn (R08.1.10).
fn item_of(cx: &mut TyCx, o: &next::TypeOfType, errors: &mut Vec<Msg>) -> Ty {
    let arg = o.arg();
    let span = arg
        .as_ref()
        .map_or(o.syntax().span(), |e| e.syntax().span());
    let fn_ref = |f: FnId| {
        Ty::Clo(Box::new(CloRef::Item(FnRef::new(
            f,
            Vec::new(),
            Vec::new(),
            0,
        ))))
    };
    let not_fn = || {
        Msg::verdict(
            cpl_diag::codes::NOT_A_FN_ITEM,
            "`type_of` takes a `fn` declared by name, not this value",
        )
    };
    let msg = match arg {
        Some(Expr::Name(n)) => {
            let Some(k) = n.ident() else {
                return Ty::Error(said::items_unread(cx.item.as_ref(), n.syntax().span()));
            };
            match cx.syms.get(k.text()).and_then(|s| (cx.names)(s)) {
                Some(Named::Fn(f)) => return fn_ref(f),
                None if cx
                    .syms
                    .get(k.text())
                    .and_then(|s| cx.env.top_value(s))
                    .is_none() =>
                {
                    Msg::verdict(
                        cpl_diag::codes::UNRESOLVED_NAME,
                        cpl_diag::msgs::check::NO_NAME_IN_SCOPE.say(&[&k.text()]),
                    )
                }
                _ => not_fn(),
            }
        }
        // `type_of(+)`: the fn of the `@operator` trait that declares it.
        Some(Expr::OpValue(op)) => {
            let k: String = (op.syntax().tokens())
                .filter(|t| {
                    !t.kind().is_trivia()
                        && !matches!(t.kind(), TokenKind::LParen | TokenKind::RParen)
                })
                .map(|t| t.text().to_string())
                .collect();
            match cx.syms.get(&k).and_then(|k| cx.env.operator(k)) {
                Some(f) => return fn_ref(f),
                None => Msg::verdict(
                    cpl_diag::codes::NOT_A_FN_ITEM,
                    format!("no `@operator` trait declares `{k}`, so it is no fn item"),
                ),
            }
        }
        _ => not_fn(),
    };
    said_ty(cx.item.as_ref(), errors, at(cx.item.as_ref(), span, msg))
}

/// Converts a type written in a body: fn types get a placeholder set the checker replaces. It
/// reads the module's scope and the signatures, and gives the type with what is wrong in it. A
/// type argument (`arg`) that is a literal or a `const` is that value: `Mod<P1>(5)`.
pub fn body_type(
    at: &BodyScope,
    axes: &HashMap<cpl_diag::Span, Ty>,
    t: &Type,
    arg: bool,
) -> (Ty, Vec<Msg>) {
    at.run_at(Some(axes), |cx, errors| match arg {
        true => conv_targ(cx, t, errors),
        false => conv(cx, t, errors),
    })
}

/// The range type `lo..hi` is when decls makes it (see [`static_axis`]), read in a body.
pub fn range_type(at: &BodyScope, re: &next::RangeExpr) -> (Ty, Vec<Msg>) {
    at.run(|cx, errors| conv_range(cx, re, errors))
}

/// Struct `d` written with the arguments `a`: the declaration of that arity, its defaults filled.
pub fn struct_args(sigs: &dyn TypeTables, d: StructId, mut a: Vec<Ty>) -> (StructId, Vec<Ty>) {
    let d = sigs.by_arity(d, a.len());
    fill_defaults(sigs.struct_defaults(d), &mut a);
    (d, a)
}

/// Alias `id` given its arguments as types, as a call writes it: `AliasBox(42)` infers the
/// parameters it doesn't write, so they arrive as the checker's fresh types, not as syntax.
pub fn alias_type(at: &BodyScope, id: AliasId, args: Vec<Ty>) -> (Ty, Vec<Msg>) {
    at.run(|cx, errors| alias(cx, id, &at.tables.alias(id).name, args, errors))
}

/// The record struct with fields written `names`: none when a name is one no declaration gave.
fn record_named(cx: &TyCx, names: &[String]) -> Option<StructId> {
    let fields = names
        .iter()
        .map(|n| cx.syms.get(n))
        .collect::<Option<Vec<_>>>()?;
    cx.env.record(&fields)
}

/// No binding is in scope where decls reads a type.
pub(super) fn unscoped(_: &str) -> Option<Ty> {
    None
}

/// `(to: X, ..B without (u, v))`: of a record, the record of its other fields after the added
/// ones; of a row-bound parameter `R`, the associated type its form's trait names, a parameter of
/// the signature (R08.4.1).
fn without(
    cx: &mut TyCx,
    form: &crate::records::Form,
    prefix: &[(String, Option<Type>)],
    base: Ty,
    span: cpl_diag::Span,
    errors: &mut Vec<Msg>,
) -> Ty {
    let missing = |cx: &TyCx, what: &str| {
        let m = Msg::verdict(
            cpl_diag::codes::UNKNOWN_FIELD,
            format!("`without` drops a field {what} lacks (R08.4.4)"),
        );
        at(cx.item.as_ref(), span, m)
    };
    match base {
        Ty::Struct(s, args, _) => {
            let Some(fs) = cx.env.record_fields(s) else {
                return said_ty(
                    cx.item.as_ref(),
                    errors,
                    missing(cx, "a type that is not a record"),
                );
            };
            let fs: Vec<String> = fs.iter().map(|f| cx.syms.text(*f).to_string()).collect();
            let Some(made) = crate::records::without_shape(form, &fs) else {
                return said_ty(cx.item.as_ref(), errors, missing(cx, "the record"));
            };
            let Some(id) = record_named(cx, &made) else {
                return unbuilt(cx.item.as_ref(), "RowWithout", errors);
            };
            let a = (made.iter())
                .map(|f| match prefix.iter().find(|(n, _)| n == f) {
                    Some((_, Some(t))) => conv(cx, t, errors),
                    Some((_, None)) => Ty::Error(said::items_unread(cx.item.as_ref(), span)),
                    // A kept field the row does not add back is the record's own.
                    None => args[fs
                        .iter()
                        .position(|x| x == f)
                        .expect("`without` keeps the record's field")]
                    .clone(),
                })
                .collect();
            Ty::Struct(id, a, Vec::new())
        }
        Ty::Param(i) => {
            let rest = format!(
                "{}.{}",
                cx.syms.text(cx.outer[i]),
                crate::records::without_member(form)
            );
            match (cx.syms.get(&rest)).and_then(|r| cx.outer.iter().position(|g| *g == r)) {
                Some(k) => {
                    if let Some(rows) = cx.rows {
                        let args = (prefix.iter())
                            .map(|(_, t)| match t {
                                Some(t) => conv(cx, t, errors),
                                None => Ty::Error(said::items_unread(cx.item.as_ref(), span)),
                            })
                            .collect();
                        rows.borrow_mut().push((i, form.clone(), args));
                    }
                    Ty::Param(k)
                }
                None => said_ty(cx.item.as_ref(), errors, missing(cx, "the row bound")),
            }
        }
        e @ Ty::Error(_) => e,
        _ => said_ty(
            cx.item.as_ref(),
            errors,
            missing(cx, "a type that is not a record"),
        ),
    }
}

/// `t` leaves some struct's parameter as `_`, directly or in an optional.
pub(super) fn has_hole(t: &Type) -> bool {
    match t {
        Type::Path(p) => generic_args(p).iter().any(|a| match a {
            GenericArg::Type(Type::Infer(_)) => true,
            GenericArg::Type(t) => has_hole(t),
            GenericArg::Param(_) => false,
        }),
        Type::Optional(o) => o.inner().is_some_and(|i| has_hole(&i)),
        Type::Tuple(ts) => ts.elems().iter().any(|(_, t)| has_hole(t)),
        Type::Record(r) => r.fields().any(|f| f.ty().is_some_and(|t| has_hole(&t))),
        _ => false,
    }
}

/// Whether `n` names a type where `cx` converts one: a generic or a declared name.
fn is_type_name(cx: &TyCx, n: &SyntaxToken) -> bool {
    cx.syms
        .get(n.text())
        .is_some_and(|s| cx.generics.contains(&s) || (cx.names)(s).is_some())
}
