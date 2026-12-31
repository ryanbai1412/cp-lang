//! Inherent impls: `impl T:` blocks, whose fns are methods of `T` (R08.1.3).
use super::build::{FnOut, ItemOut, SigCx};
use super::forms::{ImplForm, TyForm};
use super::{add_fn, unnamed, Decls, ModId, Owner, StructId, TypeNames, Within};
use crate::decls::TypeName;
use crate::sym::Sym;
use crate::ty::*;
use cpl_base::ids::ItemId;
use cpl_diag::Span;
use cpl_syntax::ast::{GenericArg, Type};

/// What an inherent impl of struct `t` adds: its header's type names and its fns, each with
/// where it is named, a method of `t` or, when `shaped`, one for a receiver of the header's shape.
pub(super) struct InherentOut {
    t: StructId,
    header: Option<TypeNames>,
    shaped: bool,
    fns: Vec<(Sym, Span, FnOut)>,
}

impl InherentOut {
    fn of(t: StructId) -> InherentOut {
        InherentOut {
            t,
            header: None,
            shaped: false,
            fns: Vec::new(),
        }
    }
}

/// Inherent impl `form` of `t` in `item` built, then folded into the scope's tables.
pub(super) fn push_inherent(d: &mut Decls, mid: ModId, item: ItemId, t: StructId, form: &ImplForm) {
    let mut io = d.item_out(&item);
    let out = inherent_impl(d.cx(), &mut io, mid, t, form);
    let made = io.into_made();
    d.absorb_item(&item, made);
    d.absorb_inherent(mid, &item, out);
}

/// `impl<F: Tag> S<F>:` adds its fns to `S`'s methods, its parameters standing for `S`'s and
/// its bounds holding of each fn as if written on it (R08.1.3).
fn inherent_impl(
    sc: SigCx,
    io: &mut ItemOut,
    mid: ModId,
    t: StructId,
    form: &ImplForm,
) -> InherentOut {
    let mut out = InherentOut::of(t);
    let TyForm::Written(Type::Path(p)) = &form.self_ty else {
        return out;
    };
    if let Some(name) = p.segments().last() {
        out.header = Some(Vec::from_iter(
            name.id().map(|id| (id, TypeName::Struct(t))),
        ));
    }
    let args: Vec<GenericArg> = p
        .generic_args()
        .map(|a| a.args().collect())
        .unwrap_or_default();
    let named = sc.type_names(mid);
    let mut generics = Vec::new();
    for a in &args {
        match a {
            GenericArg::Type(a) => unnamed(a, &named, &mut io.syms, &mut generics),
            GenericArg::Param(q) if !q.is_const() => {
                let n = q.name().map(|n| io.syms.intern(n.text()));
                generics.extend(n.filter(|n| !generics.contains(n)));
            }
            GenericArg::Param(_) => {}
        }
    }
    let bare = |a: &GenericArg| match a {
        GenericArg::Type(Type::Path(q)) => {
            q.generic_args().is_none_or(|g| g.args().next().is_none())
        }
        GenericArg::Param(q) => !q.is_const(),
        _ => false,
    };
    if !args.iter().all(bare)
        || generics.len() != args.len()
        || args.len() != sc.items.s(t).generics.len()
    {
        return shaped_impl(sc, io, mid, form, out);
    }
    // A parameter only its bounds name (`D` of `impl<S: Versioned<D, T>, D> Version<S>`) is
    // each fn's own, bound where the fn is called (R08.1.2).
    let mut only_bounds: Vec<Sym> = Vec::new();
    for b in &form.bounds {
        let mut written = vec![b.param];
        if let TyForm::Written(bt) = &b.tr {
            unnamed(bt, &named, &mut io.syms, &mut written);
        }
        for n in written {
            if !generics.contains(&n) && !only_bounds.contains(&n) && !named(n) {
                only_bounds.push(n);
            }
        }
    }
    let n_sets = sc.items.s(t).n_sets;
    let self_ty = Ty::Struct(
        t,
        (0..generics.len()).map(Ty::Param).collect(),
        (0..n_sets).map(SetTy::Param).collect(),
    );
    for m in &form.methods {
        let mut f = m.clone();
        f.bounds.splice(0..0, form.bounds.iter().cloned());
        f.generics.splice(0..0, only_bounds.iter().copied());
        let within = Within {
            owner: Some(Owner::Struct(t)),
            generics: &generics,
            sets: n_sets,
            self_ty: Some(self_ty.clone()),
            sig: None,
        };
        let at = Span::new(f.span.start, f.span.start);
        out.fns.push((f.name, at, add_fn(sc, io, mid, &f, within)));
    }
    out
}

/// `impl Rev<[D]T>:` adds each fn as one whose `self` is `Rev<[D]T>`, the header's parameters
/// its own: the struct's method for a receiver of that shape (R08.1.3).
fn shaped_impl(
    sc: SigCx,
    io: &mut ItemOut,
    mid: ModId,
    form: &ImplForm,
    mut out: InherentOut,
) -> InherentOut {
    out.shaped = true;
    let named = sc.type_names(mid);
    let mut generics = Vec::new();
    if let TyForm::Written(target) = &form.self_ty {
        unnamed(target, &named, &mut io.syms, &mut generics);
    }
    for m in &form.methods {
        let mut f = m.clone();
        f.bounds.splice(0..0, form.bounds.iter().cloned());
        f.generics.splice(0..0, generics.iter().copied());
        if let Some(p) = f.params.iter_mut().find(|p| p.is_self) {
            p.ty.get_or_insert_with(|| form.self_ty.clone());
        }
        let within = Within {
            owner: None,
            generics: &[],
            sets: 0,
            self_ty: None,
            sig: None,
        };
        let at = Span::new(f.span.start, f.span.start);
        out.fns.push((f.name, at, add_fn(sc, io, mid, &f, within)));
    }
    out
}

impl Decls {
    /// Collect's fold of an inherent impl in `item`: each fn's row, then its place among its
    /// struct's methods, a second of one name said where it is named.
    fn absorb_inherent(&mut self, mid: ModId, item: &ItemId, out: InherentOut) {
        let t = out.t;
        if let Some(header) = out.header {
            self.item_type_names.push((mid, item.clone(), header));
        }
        for (name, at, f) in out.fns {
            let fid = f.id;
            self.absorb_fn(f);
            if out.shaped {
                self.structs[t].shaped.entry(name).or_default().push(fid);
            } else if self.structs[t].methods.insert(name, fid).is_some() {
                let msg = format!(
                    "`{}` is already a method of `{}`",
                    self.syms.text(name),
                    self.s(t).name
                );
                let code = cpl_diag::codes::OVERLOAD_BY_TYPE;
                self.misdeclared.push((item.at(at), code, msg));
            }
        }
    }
}
