//! The domains a key names, taken from the bodies declaring them: a domain's rows are what
//! lets `impl_for` pick an impl for it (S11), so whatever is made from a key alone takes them.

use super::*;
use taken::group;

/// The types a key with `targs` and `sets` names: its type arguments and its sets' members.
pub(crate) fn key_tys(targs: &[CTy], sets: &[CSet]) -> Vec<CTy> {
    let members = sets.iter().flatten().map(|k| CTy::Clo(Box::new(k.clone())));
    targs.iter().cloned().chain(members).collect()
}

impl Linker<'_> {
    /// The impl `t` takes for `tr` at `args`, by decls' choice (R08.1.2), with its parameters as
    /// linked types.
    pub(crate) fn chosen(
        &mut self,
        tr: TraitId,
        args: &[Ty],
        t: &CTy,
        env: &Env,
    ) -> Option<(ImplIdx, Vec<CTy>)> {
        let want: Vec<CTy> = args.iter().map(|a| self.targ(a, env)).collect();
        // An impl is chosen over the rows of the domains its types name.
        self.take_doms(want.iter().chain([t]));
        let tys: Vec<Ty> = want.iter().map(CTy::to_lookup_ty).collect();
        let d = self.v.decls;
        let c = d.impl_for(tr, &tys, &t.to_lookup_ty())?;
        // The head's and the trait arguments' parameters as `t` and `args` have them, a lent
        // part kept; a parameter only a bound names is decls'.
        let im = d.impl_head(c.imp);
        let mut head = vec![None; im.n_generics];
        fit_cty(im.for_, t, &mut head);
        for (p, w) in im.trait_args.iter().zip(&want) {
            fit_cty(p, w, &mut head);
        }
        let none = Env {
            checks: env.checks,
            targs: &[],
            sets: &[],
            own: None,
        };
        let binds = (c.binds.iter().zip(head))
            .map(|(b, h)| h.unwrap_or_else(|| self.targ(b, &none)))
            .collect();
        Some((c.imp, binds))
    }
    /// Whether `t` is a domain meeting `tr` with no impl: its rows travel with it in `Whole` (S11).
    pub(crate) fn dom_row(&mut self, t: &CTy, tr: TraitId) -> bool {
        self.take_doms([t]);
        matches!(t, CTy::Dom(i) if self.cache.taken.domains.get(i).is_some_and(|d| d.impls.contains(&tr)))
    }
    /// Takes every domain the types `tys` name, each from the body group declaring it.
    pub(crate) fn take_doms<'t>(&mut self, tys: impl IntoIterator<Item = &'t CTy>) {
        let mut doms = Vec::new();
        tys.into_iter().for_each(|t| doms_of(t, &mut doms));
        for d in doms {
            if self.cache.taken.domains.contains_key(&d) {
                continue;
            }
            let k = self.dom_body(&d);
            self.body(&k);
            if !self.cache.taken.domains.contains_key(&d) {
                let what = format!("link found no body declaring domain {d}");
                self.errors.push(Msg::internal(what));
            }
        }
    }
    /// The body group domain `d` is declared in: its fn copy's, or the top level's.
    fn dom_body(&self, d: &DomId) -> FuncKey {
        match &d.body {
            Some(DomBody {
                fn_at: FnAt::Fn(k),
                copy,
            }) => match self.v.decls.item_fn(&d.item, *k as usize) {
                Some(g) => group(BodyOf::Fn(g), *copy),
                None => FuncKey::Main,
            },
            Some(DomBody {
                fn_at: FnAt::Statements,
                ..
            })
            | None => FuncKey::Main,
        }
    }
}

/// The domains `t` names, anywhere in it.
pub(crate) fn doms_of(t: &CTy, out: &mut Vec<cpl_ty::ty::DomId>) {
    let keys = |set: &CSet, out: &mut Vec<_>| {
        (set.iter()).for_each(|k| k.targs.iter().for_each(|t| doms_of(t, out)))
    };
    match t {
        CTy::Dom(d) => out.push(d.clone()),
        CTy::Raw(e) | CTy::Ref(e) | CTy::Lent(e) | CTy::RangeTo(e, ..) => doms_of(e, out),
        CTy::Struct(_, ts, sets) => {
            ts.all().iter().for_each(|t| doms_of(t, out));
            sets.iter().for_each(|s| keys(s, out));
        }
        CTy::Fn(args, ret, set) => {
            args.iter().chain([&**ret]).for_each(|t| doms_of(t, out));
            keys(set, out);
        }
        CTy::Clo(k) => k.targs.iter().for_each(|t| doms_of(t, out)),
        CTy::Int
        | CTy::Bool
        | CTy::Char
        | CTy::U64
        | CTy::I128
        | CTy::F64
        | CTy::Unit
        | CTy::Packed(_)
        | CTy::Range(..)
        | CTy::Const(_)
        | CTy::Error => {}
    }
}

/// What a body reads of a domain: its size, its first position, the end a value holds, or
/// whether it is counted.
#[derive(Clone, Copy)]
pub(crate) enum DomRead {
    Len,
    Lo,
    Held,
    Counted,
}

impl Linker<'_> {
    /// A domain's size, end or rows as linked at `t`: a constant where its ends are, else a
    /// read for which the instance takes `t`'s domain, so it tells alone which sizes it reads
    /// (`values::needs_one`).
    pub(crate) fn dom_read(&mut self, r: DomRead, t: &Ty, env: &Env) -> EK<CTy> {
        let t = self.targ(t, env);
        self.take_doms([&t]);
        match (r, t) {
            (DomRead::Len, t) => self.dom_len(t),
            (DomRead::Lo | DomRead::Held, CTy::Range(lo, _) | CTy::RangeTo(_, _, lo, _)) => {
                EK::Int(lo)
            }
            // `Int`'s positions are its integers, each its own place: `Int.nth(k) == k`.
            (DomRead::Lo, CTy::Int) => EK::Int(0),
            (DomRead::Lo, CTy::Dom(d)) => {
                match self.cache.taken.domains.get(&d).and_then(|d| d.start) {
                    Some(n) => EK::Int(n),
                    None => EK::DomLo(CTy::Dom(d)),
                }
            }
            (DomRead::Lo, t) => EK::DomLo(t),
            (DomRead::Counted, CTy::Dom(d)) => {
                EK::Bool(self.cache.taken.domains.get(&d).is_some_and(|d| d.counted))
            }
            (DomRead::Held, _) => EK::Int(0),
            // Only a domain has rows saying it is counted.
            (DomRead::Counted, _) => EK::Bool(false),
        }
    }
    /// Generic positions have the same representation as in lower::positions.
    /// Only an integer range stores the integer instead of its ordinal.
    pub(super) fn ordinal(&self, domain: &CTy, mut args: Vec<Arg<CTy>>) -> EK<CTy> {
        let start = if let CTy::Range(lo, _) | CTy::RangeTo(_, _, lo, _) = domain {
            *lo
        } else {
            0
        };
        args.push(Arg::Value(Expr {
            kind: EK::Int(start),
            ty: CTy::Int,
            site: 0,
        }));
        EK::Intr(Intr::SubWrap, args, 0)
    }

    /// Resolve constant sizes before threading hidden parameters. A named
    /// domain keeps its identity even when its size is a literal.
    pub(super) fn dom_len(&mut self, t: CTy) -> EK<CTy> {
        match t {
            CTy::Dom(ref d) => match self.cache.taken.domains.get(d).and_then(|d| d.count) {
                Some(n) => EK::Int(n),
                None => EK::DomLen(t),
            },
            CTy::Range(lo, hi) => EK::Int((hi - lo + 1).max(0)),
            CTy::RangeTo(d, m, lo, k) => {
                // Its count is `D.count`'s: `Domain` has no other getter a range may end at.
                if !matches!(
                    self.v.decls.intrinsic(m),
                    Some(Intrinsic::Domain(DomainOp::Count))
                ) {
                    let name = self.v.decls.fn_name(m).to_string();
                    self.errors.push(Msg::internal(format!(
                        "a range type ends at `{name}`, which link has no count for"
                    )));
                }
                let int = |kind| Expr {
                    kind,
                    ty: CTy::Int,
                    site: 0,
                };
                let of = self.dom_len(*d);
                let more = int(EK::Int(k - lo + 1));
                EK::Intr(Intr::Add, vec![Arg::Value(int(of)), Arg::Value(more)], 0)
            }
            t => EK::DomLen(t),
        }
    }
}
