//! Trait bounds a call must meet (R08.1.2): each is met by the caller's own bounds or by one
//! impl, and meeting it fixes the trait's arguments, so `sorted<S: Seq<T>, T>` learns `T`.
use super::*;
use cpl_next_base::ids::SourceId;
use cpl_next_base::unbuilt::Unbuilt;
use cpl_next_decls::decls::ImplIdx;
use cpl_next_decls::decls::Role;
use decls::TraitRef;

impl Cx<'_> {
    /// The bounds `f`'s type arguments must meet at this call.
    pub(super) fn oblige(&mut self, f: &FnRef, span: Span) {
        let fd = self.items.f(f.decl);
        let sub = Subst {
            tys: &f.targs,
            sets: &f.sets,
        };
        let stated = fd.bounds.iter().map(|b| (b, Origin::Bound));
        for ((i, r), why) in stated.chain(fd.implied.iter().map(|b| (b, Origin::Implied))) {
            let r = TraitRef {
                tr: r.tr,
                args: r.args.iter().map(|a| sub.ty(a)).collect(),
            };
            (self.b.obligations).push((f.targs[*i].clone(), r, self.b.item.at(span), why));
        }
    }
    /// Meets each bound whose type is known by now; `last` drops those never known.
    /// A trait's default fn's body takes each defaulted associated type as its default
    /// (R08.1.9): `fn cut(self) -> Self.Cut = Wrap(self)` under `type Cut = Wrap<Self, T>`.
    pub(super) fn assumed_defaults(&self, f: &decls::FnDecl) -> Option<Vec<Ty>> {
        let Some(Owner::Trait(t)) = f.owner else {
            return None;
        };
        if !matches!(f.body, decls::Body::Written | decls::Body::Value) {
            return None;
        }
        let td = self.items.t(t);
        let first = td.defaults.len() + 1 - td.assoc.len();
        let mut tys: Vec<Ty> = (0..f.generics.len().max(td.defaults.len() + 1))
            .map(Ty::Param)
            .collect();
        let mut any = false;
        for p in first..=td.defaults.len() {
            if let Some(d) = &td.defaults[p - 1] {
                tys[p] = d.clone();
                any = true;
            }
        }
        any.then_some(tys)
    }
    pub(super) fn solve(&mut self, last: bool) {
        if last {
            // A variable only an omitted default's type leaves open takes `Int`, as a literal
            // does (R08.2.11): `K` of `fn new<K: Ord>(by: ?(T -> K) = None)` called without `by`.
            let mut open = std::mem::take(&mut self.b.omitted);
            while let Some(t) = open.pop() {
                match self.shallow(&t) {
                    v @ Ty::Var(_) => {
                        self.unify(&v, &Ty::Int);
                    }
                    Ty::Raw(e) | Ty::Mut(e) | Ty::Ref(e) | Ty::Lent(e) | Ty::RangeTo(e, ..) => {
                        open.push(*e)
                    }
                    Ty::Struct(_, ts, _) => open.extend(ts),
                    Ty::Fn(ps, r, _) => {
                        open.extend(ps);
                        open.push(*r);
                    }
                    _ => {}
                }
            }
        }
        // A bound met again in one solve holds only as decls' search of impls finds it, which
        // ends: blanket impls that lead back to the bound with no base impl leave it unmet.
        let mut met: Vec<(Ty, TraitRef)> = Vec::new();
        loop {
            let pending = std::mem::take(&mut self.b.obligations);
            // A bound met by an impl may leave the impl's own bounds: they count as progress too.
            let (before, mut waiting) = (pending.len(), 0);
            for (t, r, span, why) in pending {
                // A struct whose arguments are still open meets a trait by the one impl its head
                // takes, which can fix them (`Mon<?T>: Fold<Int>` by `impl<T> Fold<T> for Mon<T>`).
                let partial = self.unknown(&t);
                if partial && !matches!(self.shallow(&t), Ty::Struct(..)) {
                    self.b.obligations.push((t, r, span, why));
                    waiting += 1;
                    continue;
                }
                let open = t.clone();
                // An unknown is the error, as zonked; a copy's parameters read as its arguments.
                let t = self.zonk(&self.concrete(&t));
                if why == Origin::Implied && matches!(t, Ty::Param(_)) {
                    continue;
                }
                if partial {
                    let Some((k, _)) = self.head_impl(&t, &r) else {
                        self.b.obligations.push((t, r, span, why));
                        continue;
                    };
                    // Its arguments are `open`'s own, not the zonked `t`'s: an open part of it
                    // stays open, with its sets.
                    let targs = vec![Ty::Error; self.impls().imp(k).generics.len()];
                    if self.take_impl(k, targs, &r, span.clone(), Some(&open)) {
                        continue;
                    }
                }
                let args: Vec<Ty> = r.args.iter().map(|a| self.zonk(a)).collect();
                let known = !self.unknown(&t) && !args.iter().any(|a| self.unknown(a));
                let key = (known && !self.items.t(r.tr).alias)
                    .then(|| (t.clone(), TraitRef { tr: r.tr, args }));
                let found = if !key.as_ref().is_some_and(|k| met.contains(k)) {
                    self.meet(&t, &open, &r, span.clone())
                } else if self.impls().holds(&t, &r) {
                    continue;
                } else {
                    Some(false)
                };
                match found {
                    Some(true) => met.extend(key),
                    Some(false) if self.mentions_error(&t) => self.poison(&r),
                    Some(false) => {
                        self.poison(&r);
                        let tr = self.items.t(r.tr).name.clone();
                        let shown = self.show(&t);
                        // A row trait no impl gives is met by a record's fields alone (R08.4.1).
                        if self.items.t(r.tr).row {
                            let text = self.row_missing(&t, &r, &shown);
                            let msg = Msg::verdict(cpl_diag::codes::ROW_MISSING_FIELD, text);
                            self.err_help_at(span, msg, None);
                            continue;
                        }
                        if let Some((f, ft)) = unmet_field(self.items, &self.impls(), &t, &r) {
                            let text = format!("`{shown}` does not implement `{tr}`");
                            let msg = Msg::verdict(cpl_diag::codes::MISSING_IMPL, text);
                            let help = format!(
                                "`{tr}` is derived field by field, and field `{}: {}` does not implement it",
                                self.items.text(f),
                                self.show(&ft)
                            );
                            self.err_help_at(span, msg, Some(help));
                            continue;
                        }
                        if matches!(&t, Ty::Struct(d, ..) if self.items.s(*d).record) {
                            let msg = Unbuilt::FieldwiseTrait { ty: shown, tr };
                            self.err_help_at(span, msg, None);
                            continue;
                        }
                        // A type no impl converts to has no `T(x)` at all; one some impl converts to
                        // takes only what converts (`List(5)` is a mismatch, `Deque(xs)` is not a call).
                        let converts = why == Origin::Construct
                            && (self.impls().impls_of(r.tr)).any(|im| {
                                matches!((&im.trait_.args[..], self.shallow(&r.args[0])),
                                    ([Ty::Struct(a, ..)], Ty::Struct(b, ..)) if *a == b)
                            });
                        if why == Origin::Construct && !converts {
                            let to = match self.shallow(&r.args[0]) {
                                Ty::Struct(d, ..) => self.items.s(d).name.clone(),
                                t => self.show(&t),
                            };
                            let msg = Msg::verdict(
                                cpl_diag::codes::WRONG_ARG_COUNT,
                                "expected 0 arguments, found 1".to_string(),
                            );
                            let help = format!(
                                "`{to}`'s `new` takes nothing, and `{shown}` has no `impl {tr}<{to}>` to convert it"
                            );
                            self.err_help_at(span.clone(), msg, Some(help));
                            continue;
                        }
                        if matches!(why, Origin::Convert | Origin::Construct) {
                            let to = (r.args.iter().map(|a| self.show(a)))
                                .collect::<Vec<_>>()
                                .join(", ");
                            let msg = Msg::verdict(
                                cpl_diag::codes::TYPE_MISMATCH,
                                format!("expected `{to}`, found `{shown}`"),
                            );
                            let to_text = matches!(self.shallow(&r.args[0]),
                                Ty::Struct(s, ..) if Some(s) == self.role_structs.role_struct(decls::Role::Str));
                            // A value's text is its `Show`; the fix writes `"{x}"` (decision 678).
                            if to_text {
                                let at = span.clone();
                                let call = self.text(span.span);
                                let arg = (call.find('(').zip(call.rfind(')')))
                                    .map(|(a, b)| call[a + 1..b].trim())
                                    .filter(|a| !a.is_empty() && !a.contains(['"', '{', '}']));
                                let mut msg = Msg::at(at.clone(), msg);
                                msg.help = Some(format!(
                                    "`Str(x)` makes a word of characters; the text of a `{shown}` is its `Show`, `\"{{x}}\"`"
                                ));
                                if let Some(arg) = arg {
                                    msg.fixes.push(cpl_next_base::msg::Fix {
                                        title: format!("write `\"{{{arg}}}\"`"),
                                        edits: vec![(at, format!("\"{{{arg}}}\""))],
                                    });
                                }
                                self.errors.push(msg);
                                continue;
                            }
                            let help = format!(
                                "`{shown}` converts to `{to}` only by its own impl: write `impl {tr}<{to}> for {shown}`"
                            );
                            self.err_help_at(span.clone(), msg, Some(help));
                            continue;
                        }
                        // Named at its root: `print(xs)` on a `List<?Int>` is `?Int` lacking
                        // `Show`, not the pack of arguments lacking `ShowAll` (R10.3.7).
                        let (root, rr) = self.impls().unmet_root(&t, &r);
                        if !self
                            .b
                            .unmet_said
                            .insert((span.clone(), root.clone(), rr.tr))
                        {
                            continue;
                        }
                        let (shown, tr) = (self.show(&root), &self.items.t(rr.tr).name);
                        let said = &self.items.t(rr.tr).unimplemented;
                        let code = said.code.unwrap_or(cpl_diag::codes::MISSING_IMPL);
                        let help = (said.help.as_ref()).map(|h| h.replace("{T}", &shown));
                        let msg =
                            Msg::verdict(code, format!("`{shown}` does not implement `{tr}`"));
                        self.err_help_at(span.clone(), msg, help);
                    }
                    None => {
                        self.b.obligations.push((t, r, span, why));
                        waiting += 1;
                    }
                }
            }
            if waiting == before {
                break;
            }
        }
        if last {
            // A bound still open at the end has one impl only if exactly one fits whatever it
            // leaves open: more is no choice (R08.1.2).
            for (t, r, span, _) in std::mem::take(&mut self.b.obligations) {
                let t = self.zonk(&self.concrete(&t));
                let n = match t {
                    Ty::Param(i) => self.stated(i, &r).len(),
                    Ty::Var(_) | Ty::Error => continue,
                    _ if self.mentions_error(&t) => continue,
                    _ => self.fitting(&t, &r).len(),
                };
                if n > 1 {
                    self.ambiguous(&t, &r, n, span);
                }
            }
        }
    }
    /// The impls of `r` that fit `t`, of the most specific rank: one written for the type
    /// beats a blanket one (R08.1.2). `Int` has `Into<Char>` and `Into<U64>`: the trait's
    /// arguments, where known, choose among them.
    fn fitting(&self, t: &Ty, r: &TraitRef) -> Vec<(ImplIdx, Vec<Ty>)> {
        let r = TraitRef {
            tr: r.tr,
            args: r.args.iter().map(|a| self.zonk(a)).collect(),
        };
        self.impls().best(t, &r)
    }
    /// The bounds type parameter `i` states for `r`'s trait whose arguments fit `r`'s:
    /// `T: Cv<Int> + Cv<Bool>` meets `T: Cv<?U>` by both until `?U` is known.
    fn stated(&self, i: usize, r: &TraitRef) -> Vec<TraitRef> {
        let tr = self.items.t(r.tr);
        (self.bound_traits(i).into_iter())
            .filter(|h| h.tr == r.tr)
            .filter(|h| {
                (tr.inputs(&h.args).iter().zip(tr.inputs(&r.args))).all(|(a, b)| self.fits(a, b))
            })
            .collect()
    }
    fn ambiguous(&mut self, t: &Ty, r: &TraitRef, n: usize, span: SourceId) {
        let (tr, shown) = (self.items.t(r.tr).name.clone(), self.show(t));
        let msg = Msg::verdict(
            cpl_diag::codes::AMBIGUOUS_METHOD,
            format!("`{shown}` has {n} impls of `{tr}` that fit here: write the trait's arguments"),
        );
        self.err_help_at(span, msg, None);
    }
    /// The one impl, of a bound on `v`, for a fn type of `arity` parameters (R08.1.4).
    pub(super) fn fn_impl(&self, v: usize, arity: usize) -> Option<(ImplIdx, TraitRef)> {
        let bounds: Vec<TraitRef> = (self.b.obligations.iter())
            .filter(|(t, ..)| self.shallow(t) == Ty::Var(v))
            .map(|(_, r, ..)| r.clone())
            .collect();
        // Any fn type of that arity: the impls that apply to it, headed ones first (R08.1.4).
        let probe = Ty::Fn(
            vec![Ty::Error; arity],
            Box::new(Ty::Error),
            SetTy::Closed(Vec::new()),
        );
        let impls = self.impls();
        let found: Vec<(ImplIdx, TraitRef)> = (bounds.iter())
            .flat_map(|r| {
                let any = TraitRef {
                    tr: r.tr,
                    args: Vec::new(),
                };
                (impls.best(&probe, &any).into_iter())
                    .filter(|(k, _)| !impls.imp(*k).blanket())
                    .map(move |(k, _)| (k, r.clone()))
            })
            .collect();
        let [(k, r)] = &found[..] else {
            return None;
        };
        Some((*k, r.clone()))
    }
    /// The fn type a lambda of `arity` parameters given for `v` is: the one impl of a trait
    /// bounding `v` that targets a fn type of that arity (`impl<T> Op<T> for (T, T) -> T`), its
    /// parameters fixed by the bound's arguments. `v` becomes that fn type, so the lambda passes
    /// as a value of it.
    pub(super) fn fn_impl_for(&mut self, v: usize, arity: usize) -> Option<Ty> {
        let (k, r) = self.fn_impl(v, arity)?;
        let impls = self.impls();
        let im = impls.imp(k).clone();
        let Ty::Fn(ps, ret, _) = &im.for_ else {
            return None;
        };
        let targs: Vec<Ty> = im.generics.iter().map(|_| self.new_ty()).collect();
        let sub = Subst {
            tys: &targs,
            sets: &[],
        };
        let f = Ty::Fn(
            ps.iter().map(|p| sub.ty(p)).collect(),
            Box::new(sub.ty(ret)),
            self.new_set(),
        );
        let args: Vec<Ty> = im.trait_.args.iter().map(|a| sub.ty(a)).collect();
        let fits = args.iter().zip(&r.args).all(|(a, b)| self.unify(a, b));
        (fits && self.unify(&Ty::Var(v), &f)).then_some(f)
    }
    /// Whether `t` is an inference variable a pending bound may make a domain: it is bound by
    /// `Domain`, or is an argument an impl of a bound takes a domain for (`N: Next<V>`).
    pub(super) fn domain_var(&self, t: &Ty) -> bool {
        let t = self.shallow(t);
        matches!(t, Ty::Var(_))
            && (self.b.obligations.iter()).any(|(o, r, ..)| {
                (Some(r.tr) == self.rows.role_trait(Role::Positions) && self.shallow(o) == t)
                    || (r.args.iter().enumerate())
                        .any(|(j, a)| self.shallow(a) == t && self.facts.arg_may_be_domain(r.tr, j))
            })
    }
    /// Whether a pending bound is on the inference variable `v`: it, not a default, fixes `v`.
    pub(super) fn obliged(&self, v: usize) -> bool {
        (self.b.obligations.iter()).any(|(t, ..)| self.shallow(t) == Ty::Var(v))
    }
    /// Whether some part of `t` is still an inference variable.
    pub(super) fn unknown(&self, t: &Ty) -> bool {
        self.holds(t, &|t| matches!(t, Ty::Var(_)))
    }
    /// Whether `t` is built from an error node's type: a verdict on it is downstream of that error.
    pub(super) fn mentions_error(&self, t: &Ty) -> bool {
        self.holds(t, &|t| *t == Ty::Error)
    }
    /// A bound that failed solves none of its arguments: what they leave unknown is the error
    /// node's type, so nothing reached through them is diagnosed again.
    fn poison(&mut self, r: &TraitRef) {
        let open = std::cell::RefCell::new(Vec::new());
        for a in &r.args {
            self.holds(a, &|t| {
                matches!(t, Ty::Var(x) if { open.borrow_mut().push(*x); true }) && false
            });
        }
        for x in open.into_inner() {
            self.own_var(x);
            self.b.tys[x] = Some(Ty::Error);
        }
    }
    fn holds(&self, t: &Ty, leaf: &dyn Fn(&Ty) -> bool) -> bool {
        match self.shallow(t) {
            t if leaf(&t) => true,
            Ty::Raw(e) | Ty::Ref(e) | Ty::Mut(e) | Ty::RangeTo(e, ..) => self.holds(&e, leaf),
            Ty::Struct(_, ts, _) => ts.iter().any(|t| self.holds(t, leaf)),
            Ty::Fn(ps, r, _) => ps.iter().any(|t| self.holds(t, leaf)) || self.holds(&r, leaf),
            _ => false,
        }
    }
    /// Whether `t` meets `r`, or `None` while `t` is not known. `open` is `t` before zonking.
    /// Why `t` misses the row trait `r`: the first field it lacks, or that it is no record.
    fn row_missing(&self, t: &Ty, r: &TraitRef, shown: &str) -> String {
        let tr = &self.items.t(r.tr).name;
        let sd = match t {
            Ty::Struct(d, ..) if self.items.s(*d).record => self.items.s(*d),
            _ => return format!("`{tr}` needs a record, but this is `{shown}`"),
        };
        // The first in declaration order, so the message is the same each run.
        let missing = (self.items.t(r.tr).methods.iter())
            .filter(|(n, f)| self.items.f(**f).getter && sd.fields.iter().all(|(g, _)| g != *n))
            .min_by_key(|(_, f)| self.items.fn_place(**f));
        match missing.map(|(n, _)| n) {
            Some(n) => {
                let n = self.syms.text(*n);
                format!("`{tr}` needs a record with `{n}`, but `{shown}` has no `{n}`")
            }
            None => format!("`{shown}` does not have the fields `{tr}` needs"),
        }
    }

    fn meet(&mut self, t: &Ty, open: &Ty, r: &TraitRef, span: SourceId) -> Option<bool> {
        let tr = self.items.t(r.tr);
        // `Copy` is met by shape, never by an impl (R05.2.4).
        if tr.plain {
            return Some(match t {
                Ty::Param(k) => {
                    let dom = self.rows.role_trait(Role::Positions);
                    let bounds = self.bound_traits(*k);
                    bounds.iter().any(|b| b.tr == r.tr || Some(b.tr) == dom)
                }
                t => t.copied(&cpl_next_decls::fields::fields(self.items)),
            });
        }
        if tr.alias {
            let sub = Subst {
                tys: &r.args,
                sets: &[],
            };
            let needs: Vec<TraitRef> = (tr.supers.iter())
                .map(|s| TraitRef {
                    tr: s.tr,
                    args: s.args.iter().map(|a| sub.ty(a)).collect(),
                })
                .collect();
            let t = t.clone();
            self.b.obligations.extend(
                needs
                    .into_iter()
                    .map(|n| (t.clone(), n, span.clone(), Origin::Bound)),
            );
            return Some(true);
        }
        // A bound the fn states is met as stated; otherwise a parameter meets a trait through a
        // blanket impl whose bounds it meets (`impl<D: Domain> Eq for D`), like any other type.
        if let Ty::Param(i) = t {
            let tr = self.items.t(r.tr);
            let mut have = self.bound_traits(*i).into_iter().filter(|h| h.tr == r.tr);
            let mut fitting = self.stated(*i, r);
            fitting.dedup();
            if fitting.len() > 1 {
                // Two stated bounds fit: wait while the bound's own arguments are open, then
                // it is ambiguous, never the first one written.
                if tr.inputs(&r.args).iter().any(|a| self.unknown(a)) {
                    return None;
                }
                let (name, shown) = (tr.name.clone(), self.show(t));
                let text = format!(
                    "`{shown}` has {} bounds of `{name}` that fit here",
                    fitting.len()
                );
                let help = "write the trait's arguments, or keep one of the bounds".to_string();
                let msg = Msg::verdict(cpl_diag::codes::AMBIGUOUS_METHOD, text);
                self.err_help_at(span, msg, Some(help));
                return Some(true);
            }
            let Some(h) = fitting.pop().or_else(|| have.next()) else {
                let i = *i;
                return Some(match self.param_impl(i, r) {
                    Some(k) => {
                        let (n, for_) = {
                            let im = self.impls().imp(k);
                            (im.generics.len(), im.for_.clone())
                        };
                        let mut targs: Vec<Ty> = (0..n).map(|_| self.new_ty()).collect();
                        if let Ty::Param(p) = for_ {
                            targs[p] = Ty::Param(i);
                        }
                        self.take_impl(k, targs, r, span, None)
                    }
                    None => self.blanket(i, r.tr),
                });
            };
            return Some(h.args.iter().zip(&r.args).all(|(a, b)| self.unify(a, b)));
        }
        // A record meets a row trait with no impl for it by its fields, each field's type its
        // argument (R08.4.1).
        if self.items.t(r.tr).row && !matches!(t, Ty::Error) && self.fitting(t, r).is_empty() {
            let Some(fs) = self.impls().row_fields(t, r) else {
                return Some(false);
            };
            return Some(
                (fs.iter()).all(|(i, ft)| r.args.get(*i).is_none_or(|a| self.unify(a, ft))),
            );
        }
        match t {
            Ty::Error => Some(true),
            _ => {
                // The impl whose trait arguments fit too: `Int` has `Into<Char>` and `Into<U64>`.
                let found = self.fitting(t, r);
                if found.len() > 1 {
                    // `want` is zonked, an open argument read as an error: the bound's own
                    // arguments say whether it is still open.
                    let inputs = self.items.t(r.tr).inputs(&r.args);
                    if self.unknown(t) || inputs.iter().any(|a| self.unknown(a)) {
                        return None;
                    }
                    self.ambiguous(t, r, found.len(), span);
                    return Some(true);
                }
                let Some((k, mut targs)) = found.into_iter().next() else {
                    return Some(false);
                };
                // The impl's arguments are `open`'s own parts where it has them, so a fn set
                // still filling (a call's result) stays the bound's set, not a copy of it now.
                let live = (self
                    .impls()
                    .impl_args(self.impls().imp(k), &self.followed(open)))
                .unwrap_or_default();
                for (a, l) in targs.iter_mut().zip(live) {
                    if l != Ty::Error {
                        *a = l;
                    }
                }
                Some(self.take_impl(k, targs, r, span, None))
            }
        }
    }
    /// `r` met by impl `k` at `targs`: its bounds become obligations and its trait arguments
    /// are the bound's, as its type is `open`'s when that is still open.
    fn take_impl(
        &mut self,
        k: ImplIdx,
        targs: Vec<Ty>,
        r: &TraitRef,
        span: SourceId,
        open: Option<&Ty>,
    ) -> bool {
        // A parameter the type does not fix (`impl Keyed<Int, T> for Str`) is fixed by the bound.
        let targs: Vec<Ty> = (targs.into_iter())
            .map(|a| if a == Ty::Error { self.new_ty() } else { a })
            .collect();
        // A set the impl's head holds (a struct's fn-typed field) is the bound's, whatever it is.
        let n_sets = {
            let im = self.impls().imp(k);
            let mut n = set_params(&im.for_);
            im.trait_.args.iter().for_each(|a| n = n.max(set_params(a)));
            n
        };
        let sets: Vec<SetTy> = (0..n_sets).map(|_| self.new_set()).collect();
        let im = self.impls().imp(k);
        let sub = Subst {
            tys: &targs,
            sets: &sets,
        };
        let args: Vec<Ty> = im.trait_.args.iter().map(|a| sub.ty(a)).collect();
        let needs: Vec<(Ty, TraitRef)> = (im.bounds.iter())
            .map(|(i, b)| {
                let b = TraitRef {
                    tr: b.tr,
                    args: b.args.iter().map(|a| sub.ty(a)).collect(),
                };
                (targs[*i].clone(), b)
            })
            .collect();
        let for_ = sub.ty(&im.for_);
        self.b.obligations.extend(
            needs
                .into_iter()
                .map(|(t, b)| (t, b, span.clone(), Origin::Bound)),
        );
        let open = match (open.map(|t| self.shallow(t)), for_) {
            (Some(Ty::Struct(_, have, _)), Ty::Struct(_, want, _)) => {
                have.into_iter().zip(want).collect()
            }
            _ => Vec::new(),
        };
        open.iter().all(|(a, b)| self.unify(a, b))
            && args.iter().zip(&r.args).all(|(a, b)| self.unify(a, b))
    }
    /// The one blanket impl of `r` with trait arguments whose bounds on its target parameter
    /// `i`'s own bounds name: `S: Seq<T>` meets `Into<List<T>>` by
    /// `impl<S: Seq<T>, T> Into<List<T>> for S`; the bounds fix the impl's other parameters.
    fn param_impl(&self, i: usize, r: &TraitRef) -> Option<ImplIdx> {
        let have: Vec<TraitId> = self.bound_traits(i).iter().map(|h| h.tr).collect();
        // Its trait's arguments fit too: `S: Seq<T>` converts to `List<T>` by
        // `impl<S: Seq<T>, T> Into<List<T>> for S`, not by `Into<Str>`'s blanket.
        let fit = |im: &decls::ImplDecl| {
            let open = vec![Ty::Error; im.generics.len()];
            let sub = Subst {
                tys: &open,
                sets: &[],
            };
            (im.trait_.args.iter().zip(&r.args)).all(|(a, b)| self.fits(&sub.ty(a), b))
        };
        let impls = self.impls();
        let any = TraitRef {
            tr: r.tr,
            args: Vec::new(),
        };
        let found: Vec<ImplIdx> = (impls.best_given(&Ty::Param(i), &any, &have).into_iter())
            .map(|(k, _)| k)
            .filter(|&k| {
                let im = impls.imp(k);
                !im.trait_.args.is_empty() && im.blanket() && fit(im)
            })
            .collect();
        let [k] = found[..] else {
            return None;
        };
        Some(k)
    }
    /// The one impl of `r` for a struct whose arguments are still open, by its head alone.
    fn head_impl(&self, t: &Ty, r: &TraitRef) -> Option<(ImplIdx, Vec<Ty>)> {
        let impls = self.impls();
        let headed = |im: &decls::ImplDecl| !im.blanket() && impls.fits_impl(im, t).is_some();
        if (impls.trait_impls(r.tr))
            .filter(|(_, im)| headed(im))
            .count()
            != 1
        {
            return None;
        }
        let any = TraitRef {
            tr: r.tr,
            args: Vec::new(),
        };
        (impls.best(t, &any).into_iter()).find(|(k, _)| !impls.imp(*k).blanket())
    }
    /// Whether type parameter `i` meets `tr` through a blanket impl whose bounds its own bounds
    /// meet: `impl<D: Domain> Eq for D` gives every `D: Domain` its `==`.
    /// A domain parameter (`Decls::domain_params`) meets `Domain` and what `Domain` gives.
    pub(super) fn blanket(&self, i: usize, tr: TraitId) -> bool {
        let mut have: Vec<TraitId> = self.bound_traits(i).iter().map(|h| h.tr).collect();
        if (self.b.decl).is_some_and(|f| self.facts.domain_params(f).contains(&i)) {
            have.extend(self.rows.role_trait(Role::Positions));
        }
        if (self.b.decl).is_some_and(|f| self.facts.ordered_params(f).contains(&i)) {
            have.extend(self.rows.role_trait(Role::Order));
        }
        // Blankets chain: `impl<D: Domain + Eq> Ord for D` holds once `impl<D: Domain> Eq for D`
        // has given `Eq`.
        let unheaded = self.items.impl_traits(&Ty::Param(0));
        let blankets: Vec<&decls::ImplDecl> = (unheaded.iter())
            .flat_map(|&t| self.items.impls_by_trait(t))
            .map(|&k| self.items.imp(k))
            .filter(|im| im.trait_.args.is_empty() && matches!(im.for_, Ty::Param(_)))
            .collect();
        loop {
            if have.contains(&tr) {
                return true;
            }
            let given: Vec<TraitId> = (blankets.iter())
                .filter(|im| !have.contains(&im.trait_.tr))
                .filter(|im| {
                    (im.bounds.iter())
                        .filter(|(k, _)| im.for_ == Ty::Param(*k))
                        .all(|(_, b)| have.contains(&b.tr))
                })
                .map(|im| im.trait_.tr)
                .collect();
            if given.is_empty() {
                return false;
            }
            have.extend(given);
        }
    }
    /// The traits the fn being checked bounds its type parameter `i` by, with their supertraits (R08.1.1).
    /// `if T: Tr<A>:`: a test of `T` against the bound, which each instance decides (R08.2.9).
    pub(super) fn has_bound(&mut self, c: &next::BoundCond, span: Span) -> TExpr {
        let error = TExpr {
            kind: TK::Error,
            ty: Ty::Error,
            span,
        };
        let mut pre = Vec::new();
        let Some(subject) = c.subject() else {
            return error;
        };
        let t = self.body_ty(&subject, &mut pre);
        let mut bounds = c
            .bound()
            .into_iter()
            .flat_map(|b| b.types().collect::<Vec<_>>());
        let (Some(next::Type::Path(bound)), None) = (bounds.next(), bounds.next()) else {
            self.err(span, Unbuilt::BoundNotNamed);
            return error;
        };
        let name: Vec<String> = bound.segments().map(|s| s.text().to_string()).collect();
        let name = name.join(".");
        let found = self
            .syms
            .get(&name)
            .and_then(|n| self.names.named(self.b.module, n));
        let Some(decls::Named::Trait(tr)) = found else {
            let code = cpl_diag::codes::UNKNOWN_TYPE;
            let at = self.at(&bound);
            self.err(at, Msg::verdict(code, format!("unknown trait `{name}`")));
            return error;
        };
        let written: Vec<next::GenericArg> = bound
            .generic_args()
            .map_or_else(Vec::new, |g| g.args().collect());
        let mut args = Vec::new();
        for a in written {
            let next::GenericArg::Type(a) = a else {
                self.err(span, Unbuilt::BoundNotNamed);
                return error;
            };
            args.push(self.body_ty_open(&a, &[], &mut pre, true));
        }
        let r = decls::with_defaults(self.items, TraitRef { tr, args }, &t);
        if t == Ty::Error {
            return error;
        }
        TExpr {
            kind: TK::HasBound(t, r),
            ty: Ty::Bool,
            span,
        }
    }
    pub(super) fn bound_traits(&self, i: usize) -> Vec<TraitRef> {
        self.bounds_of(i, true)
    }
    /// `bound_traits`, or with `implied` false only those written: a stated bound or an
    /// `if T: Tr:`, not the `Domain` a domain parameter meets unwritten.
    pub(super) fn bounds_of(&self, i: usize, implied: bool) -> Vec<TraitRef> {
        let Some(decl) = self.b.decl else {
            return Vec::new();
        };
        let fd = self.items.f(decl);
        let mut traits: Vec<TraitRef> = (fd.bounds.iter().chain(&fd.implied))
            .filter(|(pi, _)| *pi == i)
            .map(|(_, r)| r.clone())
            .collect();
        let dom = implied && self.facts.domain_params(decl).contains(&i);
        let ordered = implied && self.facts.ordered_params(decl).contains(&i);
        let implied = [
            self.rows.role_trait(Role::Positions).filter(|_| dom),
            self.rows.role_trait(Role::Order).filter(|_| ordered),
        ];
        for tr in implied.into_iter().flatten() {
            let r = TraitRef {
                tr,
                args: Vec::new(),
            };
            if !traits.contains(&r) {
                traits.push(r);
            }
        }
        for (j, r) in &self.b.assumed {
            if *j == i && !traits.contains(r) {
                traits.push(r.clone());
            }
        }
        let mut k = 0;
        while k < traits.len() {
            let r = traits[k].clone();
            for sup in &self.items.t(r.tr).supers {
                let sub = Subst {
                    tys: &r.args,
                    sets: &[],
                };
                let s = TraitRef {
                    tr: sup.tr,
                    args: sup.args.iter().map(|t| sub.ty(t)).collect(),
                };
                if !traits.contains(&s) {
                    traits.push(s);
                }
            }
            k += 1;
        }
        traits
    }
}

/// The first field of struct `t` whose type does not meet `@derive` trait `r`, with that type:
/// why `t` has no derived impl of it (R08.1.6).
fn unmet_field(
    items: &dyn Items,
    impls: &decls::Impls<'_>,
    t: &Ty,
    r: &TraitRef,
) -> Option<(Sym, Ty)> {
    let Ty::Struct(s, targs, _) = t else {
        return None;
    };
    if !items.t(r.tr).derived {
        return None;
    }
    let sub = Subst {
        tys: targs,
        sets: &[],
    };
    (items.s(*s).fields.iter())
        .map(|(n, ft)| (*n, sub.ty(ft)))
        .find(|(_, ft)| !impls.holds(ft, r))
}

/// The bounds the arguments of each struct in `t` must meet, `deep` into its arguments too:
/// `Hold<Int, Str>` asks `Str: Tagged<Int>` of `struct Hold<T, A: Tagged<T>>` (R08.2.1). A
/// domain its body makes is its own, never asked.
pub(super) fn struct_bounds(items: &dyn Items, t: &Ty, deep: bool, out: &mut Vec<(Ty, TraitRef)>) {
    let go = |t: &Ty, out: &mut Vec<(Ty, TraitRef)>| {
        if deep {
            struct_bounds(items, t, deep, out);
        }
    };
    match t {
        Ty::Struct(d, ts, sets) => {
            let s = items.s(*d);
            let sub = Subst { tys: ts, sets };
            for (i, r) in &s.bounds {
                if s.owned.iter().any(|o| o.0 == *i) || ts.len() <= *i {
                    continue;
                }
                let args = r.args.iter().map(|a| sub.ty(a)).collect();
                out.push((ts[*i].clone(), TraitRef { tr: r.tr, args }));
            }
            ts.iter().for_each(|t| go(t, out));
        }
        Ty::Raw(e) | Ty::Ref(e) | Ty::Mut(e) => go(e, out),
        Ty::Fn(ps, r, _) => ps.iter().chain([&**r]).for_each(|t| go(t, out)),
        _ => {}
    }
}

/// One past the highest set parameter `t` holds.
fn set_params(t: &Ty) -> usize {
    let set = |s: &SetTy| match s {
        SetTy::Param(i) => i + 1,
        _ => 0,
    };
    match t {
        Ty::Struct(_, ts, ss) => (ts.iter().map(set_params))
            .chain(ss.iter().map(set))
            .max()
            .unwrap_or(0),
        Ty::Fn(ps, r, s) => (ps.iter().map(set_params))
            .chain([set_params(r), set(s)])
            .max()
            .unwrap_or(0),
        Ty::Raw(e) | Ty::Mut(e) | Ty::Ref(e) | Ty::Lent(e) => set_params(e),
        _ => 0,
    }
}
