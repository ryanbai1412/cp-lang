//! Bound calls and the closure sets they contribute must select the same instance.
use super::*;
use cpl_base::sym::Sym;

/// The trait arguments select the impl. Only then do we apply the method's own
/// type and set arguments, whether this came from a call or a result slot.
pub(super) struct TraitCall<'a> {
    pub tr: TraitId,
    pub method: Sym,
    pub decl: Option<FnId>,
    pub self_ty: &'a Ty,
    pub args: &'a [Ty],
    pub targs: &'a [Ty],
    pub sets: &'a [SetTy],
    pub ctx: u64,
}

impl Linker<'_> {
    pub(super) fn trait_key(&mut self, call: TraitCall<'_>, env: &Env) -> Option<InstKey> {
        let mut key = self.select_method(&call, env)?;
        key.targs
            .extend(call.targs.iter().map(|t| self.targ(t, env)));
        self.in_copy(&mut key, call.decl, call.ctx);
        if let (Some(g), Some(tm)) = (key.func.decl(), call.decl) {
            let d = self.v.decls;
            let impl_sets = d.n_sets(g).saturating_sub(d.n_sets(tm));
            key.sets.resize(impl_sets, CSet::default());
            key.sets.extend(call.sets.iter().map(|s| self.set(s, env)));
        }
        Some(key)
    }

    fn select_method(&mut self, call: &TraitCall<'_>, env: &Env) -> Option<InstKey> {
        let st = self.targ(call.self_ty, env).unlent().clone();
        // `Self` of a trait's fn as an item nothing calls (`+` as a value): nothing runs it.
        if st == CTy::Error {
            return None;
        }
        // The impl's sets are its target's: a struct's, or a fn type's own set.
        let sets = if let CTy::Struct(_, _, ss) = &st {
            ss.clone()
        } else if let CTy::Fn(_, _, s) = &st {
            vec![s.clone()]
        } else {
            Vec::new()
        };
        let d = self.v.decls;
        // The trait's own fn, with `Self` and the trait's arguments for its parameters:
        // what an impl leaves to the default, and what a type meeting the trait without
        // an impl (a domain, for `Domain`) runs.
        let default = |trait_args: Vec<CTy>| {
            call.decl.filter(|&tm| !d.bodiless(tm)).map(|tm| InstKey {
                checks: env.checks,
                func: FuncKey::Decl(tm),
                targs: std::iter::once(st.clone()).chain(trait_args).collect(),
                sets: Vec::new(),
            })
        };
        let found = match self.chosen(call.tr, call.args, &st, env) {
            Some((k, binds)) => match d.impl_method(k, call.method) {
                Some((m, true)) => Some(InstKey {
                    checks: env.checks,
                    func: FuncKey::Decl(m),
                    targs: vec![st.clone()],
                    sets: Vec::new(),
                }),
                Some((m, false)) => Some(InstKey {
                    checks: env.checks,
                    func: self.receiver_key(m, &st, call.ctx),
                    targs: binds,
                    sets,
                }),
                None => {
                    let env = Env {
                        checks: env.checks,
                        targs: &binds,
                        sets: &sets,
                        own: None,
                    };
                    default(
                        d.impl_head(k)
                            .trait_args
                            .iter()
                            .map(|t| self.targ(t, &env))
                            .collect(),
                    )
                }
            },
            None if self.dom_row(&st, call.tr) => {
                default(call.args.iter().map(|t| self.targ(t, env)).collect())
            }
            None => None,
        };
        if found.is_none() {
            self.errors.push(Msg::internal(format!(
                "no impl provides `{}` for this type",
                d.text(call.method)
            )));
        }
        found
    }

    // A bound call resolves only after ownership. A concrete receiver can
    // therefore need the same lent copy as a directly named method.
    fn receiver_key(&mut self, method: FnId, receiver: &CTy, ctx: u64) -> FuncKey {
        if ctx == 0 && matches!(receiver, CTy::Struct(_, args, _) if !args.fields().is_empty()) {
            if let Some(param) = self.v.decls.self_ty(method) {
                let shape = self.receiver_layout(param, receiver);
                if &shape != param {
                    return self.lent_key(method, &[Some(shape)]);
                }
            }
        }
        FuncKey::Decl(method)
    }

    // Rebuild the field suffix in the implementation's parameter space.
    // Type parameters already take their layout from the impl bindings.
    fn receiver_layout(&self, written: &Ty, actual: &CTy) -> Ty {
        if matches!(written, Ty::Param(_) | Ty::Lent(_)) {
            return written.clone();
        }
        if let CTy::Lent(inner) = actual {
            return Ty::Lent(Box::new(self.receiver_layout(written, inner)));
        }
        let (Ty::Struct(d, args, sets), CTy::Struct(e, linked, _)) = (written, actual) else {
            return written.clone();
        };
        if d != e {
            return written.clone();
        }
        let mut marked: Vec<_> = args
            .iter()
            .zip(linked.iter())
            .map(|(arg, ty)| self.receiver_layout(arg, ty))
            .collect();
        if !linked.fields().is_empty() {
            let sub = Subst { tys: &marked, sets };
            let fields: Vec<_> = (self.v.structs)(*d)
                .iter()
                .zip(linked.fields())
                .map(|(field, ty)| self.receiver_layout(&sub.ty(field), ty))
                .collect();
            marked.extend(fields);
        }
        Ty::Struct(*d, marked, sets.clone())
    }
}
