//! A call's parameters as it binds its arguments to them: a fn's, a constructor's fields, or a
//! fn value's.
use super::expr::named_params;
use super::*;

/// A parameter as a call binds it.
pub(super) struct Formal<'d> {
    pub label: &'d str,
    /// What its fn's body calls it.
    pub name: &'d str,
    /// A jagged parameter's written range (`k: 0..=n`), read with each earlier parameter's name
    /// bound to its argument.
    pub written: Option<next::Type>,
    pub ty: Ty,
    pub mutable: bool,
    /// A `var` parameter, which takes ownership of its argument.
    pub owned: bool,
    /// Written `List<T>` or `Str`: a lent view does not fill it (R07.4.17).
    pub grows: bool,
    /// A read-only `[K]T` as the call has it; true when the callee reads it as the array.
    pub indexed: Option<(Ty, bool)>,
    pub named_only: bool,
    pub variadic: bool,
    /// Its expression, read in the module and with spans from the item that declares it, and
    /// the types the declaration's type parameters stand for at this call.
    pub default: Option<DefaultAt<'d>>,
    /// Its default's `@reject`, its `when` types as this call has them (R06.4.17).
    pub reject: Option<Rejected>,
    /// What a label naming it names: its fn's parameter or its struct's field.
    pub names: Option<Resolution>,
}

/// A `@reject`ed default a call took: the error it is when each type is the one named.
pub(super) struct Rejected {
    pub when: Vec<(Ty, Ty)>,
    pub code: cpl_diag::Code,
    pub text: String,
}

/// A default's expression, its module and item, its type parameters' types at the call, and
/// the struct whose own fn it is, whose type parameters' defaults settle what the call left open.
pub(super) type DefaultAt<'d> = (
    &'d next::Expr,
    ModId,
    ItemId,
    Vec<(Sym, Ty)>,
    Option<StructId>,
);

impl<'d> Formal<'d> {
    /// A parameter of a fn value: a nested fn's is labelled by its name; a lambda's has none.
    pub(super) fn positional(name: &'d str, written: Option<next::Type>, ty: Ty) -> Formal<'d> {
        let (ty, mutable) = match ty {
            Ty::Mut(t) => (*t, true),
            t => (t, false),
        };
        Formal {
            label: name,
            name,
            written,
            ty,
            mutable,
            owned: false,
            grows: false,
            indexed: None,
            named_only: false,
            variadic: false,
            default: None,
            reject: None,
            names: None,
        }
    }
}

impl Infer<'_> {
    /// The parameters of a fn as a call binds them.
    pub(super) fn formals<'d>(
        &self,
        sub: &Subst,
        f: FnId,
        fd: &'d decls::FnDecl,
    ) -> Vec<Formal<'d>> {
        let named = named_params(&fd.generics, sub);
        let arrays = self.array_params(f, fd);
        let owner = match fd.owner {
            Some(decls::Owner::Struct(s)) => Some(s),
            Some(decls::Owner::Trait(_) | decls::Owner::Impl(_)) | None => None,
        };
        (fd.params.iter().enumerate())
            .map(|(k, p)| Formal {
                names: (p.label == p.name).then_some(Resolution::Param { fn_: f, index: k }),
                label: &p.label,
                name: &p.name,
                written: p.written.clone(),
                ty: sub.ty(&p.ty),
                mutable: p.mutable,
                owned: p.owned,
                grows: self.grows(&p.ty),
                indexed: p.indexed.as_ref().map(|t| (sub.ty(t), arrays[k])),
                named_only: p.named_only,
                variadic: p.variadic,
                default: (p.default.as_ref())
                    .map(|e| (e, fd.module, fd.item.clone(), named.clone(), owner)),
                reject: p.reject.as_ref().map(|r| Rejected {
                    when: (r.when.iter())
                        .map(|(i, t)| (sub.ty(&Ty::Param(*i)), t.clone()))
                        .collect(),
                    code: r.code,
                    text: r.text.clone(),
                }),
            })
            .collect()
    }
    /// Records what each label the source writes in `args` names, as `formals` say.
    pub(super) fn resolve_labels(&mut self, args: &[call::CallArg], formals: &[Formal<'_>]) {
        for a in args {
            let (Some(label), Some(at)) = (&a.label, a.label_at) else {
                continue;
            };
            let formal = formals.iter().find(|f| f.label == label);
            if let Some(names) = formal.and_then(|f| f.names.clone()) {
                self.resolve(at, names);
            }
        }
    }
}
