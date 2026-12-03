//! The members a receiver offers: every name that could be one, kept when the lookup a
//! written `recv.name` takes resolves it (editor/features/complete.md §1a).

use super::resolved::Called;
use super::*;

/// A member a receiver offers, and what `recv.name` would resolve to.
#[derive(Clone, Debug, PartialEq)]
pub struct Offered {
    pub name: String,
    /// A field, or the method with no type arguments solved yet.
    pub to: Resolution,
}

impl Infer<'_> {
    /// The members `recv` offers in this body, by name: what completion lists after `recv.`.
    /// Each is answered as `member_on` answers a written name, and leaves no trace.
    pub(super) fn members_of(&mut self, recv: &Ty) -> Vec<Offered> {
        let rt = self.recv_ty(recv);
        if matches!(rt, Ty::Error | Ty::Var(_)) {
            return Vec::new();
        }
        let syms = self.syms;
        let mut names = self.member_names(&rt);
        names.sort_by(|a, b| syms.text(*a).cmp(syms.text(*b)));
        names.dedup();
        (names.into_iter())
            .filter_map(|n| {
                let to = self.probe(|c| c.member_answer(&rt, n))?;
                let name = syms.text(n).to_string();
                Some(Offered { name, to })
            })
            .collect()
    }

    /// Every name that could be a member of `rt`: its fields and own methods, the fns of the
    /// traits it has impls of (or a parameter's bounds), the library methods, and the module's
    /// fns with a `self`. Most are not; `member_answer` keeps those that are.
    fn member_names(&self, rt: &Ty) -> Vec<Sym> {
        let mut names = self.methods.method_names();
        let traits = if let Ty::Param(i) = rt {
            (self.bound_traits(*i).into_iter()).map(|r| r.tr).collect()
        } else {
            let mut trs = self.items.impl_traits(rt);
            trs.extend(self.dom_rows.iter().map(|im| im.trait_.tr));
            trs
        };
        for tr in traits {
            names.extend(self.methods.trait_fns(tr).into_iter().map(|(n, _)| n));
        }
        if let Ty::Struct(s, ..) = rt {
            let sd = self.items.s(*s);
            names.extend(sd.fields.iter().map(|f| f.0));
            names.extend(sd.methods.keys().chain(sd.shaped.keys()));
        }
        let own = |n: &decls::Named| matches!(n, decls::Named::Fn(f) if self.items.f(*f).self_ty.is_some());
        let module = self.names.names(self.b.module).into_iter();
        names.extend(module.filter(|(_, n)| own(n)).map(|(s, _)| s));
        names
    }

    /// What `recv.n` resolves to on a receiver of type `rt`, in `member_on`'s order: a bound's
    /// fn, then a member the module may name, then an extension fn whose `self` `rt` fits.
    fn member_answer(&mut self, rt: &Ty, n: Sym) -> Option<Resolution> {
        let at = Span::new(0, 0);
        let name = Called::made(self.syms, self.syms.text(n), at);
        if let Ty::Param(i) = rt {
            if let Ok(Some((_, fn_))) = self.bound_giving(*i, name, |_| true, at) {
                return Some(Resolution::Method {
                    fn_,
                    targs: Vec::new(),
                });
            }
        } else if let Some(m) = self.member_named(rt, Some(n)) {
            let module = self.b.module;
            if decls::hidden_member(self.items, self.names, &m, rt, name.text, module).is_some() {
                return None;
            }
            return match m {
                decls::Member::Method(fn_, ..) => Some(Resolution::Method {
                    fn_,
                    targs: Vec::new(),
                }),
                decls::Member::Field(index, _) => {
                    let Ty::Struct(struct_, ..) = rt else {
                        return None;
                    };
                    Some(Resolution::Field {
                        struct_: *struct_,
                        index,
                    })
                }
            };
        }
        let decls::Named::Fn(fn_) = self.extension(rt, name)? else {
            return None;
        };
        let fits = decls::self_fits(self.items, fn_, rt) && self.self_bounds_met(fn_, rt);
        fits.then_some(Resolution::Method {
            fn_,
            targs: Vec::new(),
        })
    }

    /// Whether `rt` meets the bounds of the generic `self` of `fn_`: a library method on every
    /// `S: Seq<T>` is no member of a struct with no `Seq` impl, though its lookup finds it.
    fn self_bounds_met(&self, fn_: FnId, rt: &Ty) -> bool {
        let f = self.items.f(fn_);
        let Some(Ty::Param(p)) = &f.self_ty else {
            return true;
        };
        let on_self = f.bounds.iter().filter(|(i, _)| i == p);
        let met = |r: &TraitRef| match rt {
            Ty::Param(i) => self.bound_traits(*i).iter().any(|b| b.tr == r.tr),
            other => self.impls().has_impl(other, r.tr),
        };
        on_self.into_iter().all(|(_, r)| met(r))
    }
}
