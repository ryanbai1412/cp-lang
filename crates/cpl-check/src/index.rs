//! Index syntax: `s[k]` reads through `Indexed`, `s[r]` calls the `@index` fn that cuts a view
//! (R07.4.5, R07.4.17).
use super::*;
use cpl_base::unbuilt::Unbuilt;
use cpl_items::decls::Role;
use std::collections::HashMap;

impl Infer<'_> {
    pub(super) fn double_index(&mut self, whole: Span, first: Span, key: Span) -> Cause {
        let msg = cpl_diag::msgs::check::REMOVED_SYNTAX_INDEXES_TWICE_0_3;
        let text = msg.say(&[&self.text(first), &self.text(key)]);
        let help = "all indices go in one pair of brackets: `g[r, c]`, never `g[r][c]`";
        self.fail_help(
            whole,
            Msg::verdict(msg.code(), text),
            Some(help.to_string()),
        )
    }

    /// A table can hold arrays. Consume the table coordinates first,
    /// then index the resulting cell in the same brackets (R01.8.5).
    pub(super) fn read_indices(
        &mut self,
        mut base: TExpr,
        mut parts: &[next::Expr],
        span: Span,
    ) -> TExpr {
        while let Some((n, _)) = self.table_prefix(&base.ty, parts.len()) {
            let key = match self.index_parts(&base.ty, &parts[..n], span) {
                Ok(key) => self.index_arg(&base.ty, key),
                Err(said) => return Self::error_said(span, said),
            };
            base = self.elem(base, key, span);
            parts = &parts[n..];
        }
        let key = if let [one] = parts {
            self.expr(one, key_hint(one))
        } else {
            match self.index_parts(&base.ty, parts, span) {
                Ok(key) => key,
                Err(said) => return Self::error_said(span, said),
            }
        };
        match self.index_fn(&base.ty, &key.ty) {
            Some(f) => self.index_call(f, base, vec![Some(key)], span),
            None => {
                let key = self.index_arg(&base.ty, key);
                self.elem(base, key, span)
            }
        }
    }

    /// `recv.name(args)` with already-typed arguments: used for `get` and `set` behind indexing.
    /// `s[i]` is `s.at(i)` of its `Indexed` impl (R12.4.5), read in place; a method of
    /// the type's own named `at` is not indexing.
    pub(super) fn elem(&mut self, s: TExpr, i: TExpr, span: Span) -> TExpr {
        let at = self.index_read();
        let rt = self.recv_ty(&s.ty);
        let read = match self.read_member(&rt) {
            Some(m) => Some(m),
            None => self.read_member_at(&rt, &i.ty, span),
        };
        let call = match (&rt, read) {
            (Ty::Param(p), _) => self.bound_call(*p, s, &at, vec![TArg::read(i)], span),
            (_, Some(decls::Member::Method(m, ts, ss))) => {
                self.call_member(s, (m, ts, ss), vec![TArg::read(i)], span, false)
            }
            // A struct that reads as an indexed type indexes as it (R06.4.12).
            _ if self.reads_by_coerce(&s.ty) => {
                let s = self.read(s);
                return self.elem(s, i, span);
            }
            _ => {
                let clash = self.clash_in(&rt);
                let shown = self.show(&rt);
                let text = format!("`{shown}` is not indexed: it has no `Indexed` impl");
                let msg = Msg::verdict(cpl_diag::codes::NOT_INDEXABLE, text);
                return Self::error_said(span, self.report(span, msg, clash));
            }
        };
        TExpr {
            ty: call.ty.clone(),
            kind: TK::Elem(Box::new(call)),
            span,
        }
    }
    /// Whether `t` is the type the `@index` fns take as a key: a `Range` (R07.4.17).
    pub(super) fn is_range(&mut self, t: &Ty) -> bool {
        matches!(*self.shallow_ref(t), Ty::Struct(s, ..) if Some(s) == self.range_struct())
    }
    /// The `Range` struct: the key of the `@index` fn that cuts any indexed `S` (R07.4.17).
    pub(super) fn range_struct(&self) -> Option<StructId> {
        self.marks.index_key(1)
    }
    /// A range-cut view keeps its parent's keys. Unlike a dynamic index, a
    /// constant must be proven inside the cut, even on a run (R07.4.5).
    pub(super) fn literal_key(&mut self, base: &TExpr, key: &TExpr) {
        let Ty::Struct(sid, ..) = self.shallow_ref(&base.ty) else {
            return;
        };
        if !self.constant(key) || !self.items.index_view(*sid) {
            return;
        }
        let Some(v) = self.exact_key(key) else {
            return;
        };
        // A negative literal already has its own index diagnostic.
        if matches!(&key.kind, TK::Neg(x) if matches!(x.kind, TK::Int(_))) {
            return;
        }
        let keys = self.view_keys(base);
        if keys.is_some_and(|(lo, hi)| lo <= v && v < hi) {
            return;
        }
        let at = key.span;
        let reason = if keys.is_some() {
            "is not one of the view's keys"
        } else {
            "is not proven to be one of the view's keys"
        };
        self.err(
            at,
            Msg::verdict(cpl_diag::codes::NOT_INDEXABLE, format!("`[{v}]` reads key {v}, which {reason}: write `.nth({v})` for its element {v}, or index the source for its key {v}")),
        );
    }
    pub(super) fn domain_mismatch(&self, have: &Ty, want: &Ty) -> bool {
        // Both positions and cuts carry the domain's identity (R04.3.1).
        let positions = |a: &Ty, b: &Ty| matches!((a, b), (Ty::Dom(_), Ty::Dom(_)));
        positions(self.shallow_ref(have), self.shallow_ref(want))
            || matches!((self.cut_domain(have), self.cut_domain(want)),
                (Some(a), Some(b)) if positions(&a, &b))
    }
    /// A declared domain, or a type that implements core's `Domain`.
    pub(super) fn is_domain(&self, t: &Ty) -> bool {
        match t {
            Ty::Dom(_) => true,
            Ty::Struct(..) | Ty::Char | Ty::Bool => (self.rows.role_trait(Role::Positions))
                .is_some_and(|tr| self.impls().has_impl(t, tr)),
            _ => false,
        }
    }
    /// Whether a value of type `t` reads as its value to be a key of type `k`.
    fn reads_into(&self, k: &Ty, t: &Ty) -> bool {
        let t = self.zonk(t);
        !matches!(k, Ty::Var(_)) && *k != t && !self.reads_by_coerce(k) && self.reads_by_coerce(&t)
    }
    pub(super) fn index_arg(&mut self, base: &Ty, i: TExpr) -> TExpr {
        // An entry indexes by its value, as everywhere it reads as one: `pts[lo.last!]`.
        let k = self.key_of(base).map(|k| self.zonk(&k));
        let i = if k.is_some_and(|k| self.reads_into(&k, &i.ty)) {
            self.read(i)
        } else {
            i
        };
        let i = match self.key_of(base) {
            Some(k) if self.range_keyed(&k).is_some() && self.is_range(&i.ty) => {
                self.coerce(i, &k, Why::Position)
            }
            Some(k) => self.fit_key(&k, base, i),
            None => i,
        };
        // A position of one domain never indexes an array over another (R04.3.1).
        if let Some(k) = self.key_of(base) {
            let (k, t) = (self.zonk(&k), self.zonk(&i.ty));
            // A key holding an error is that error's, not a second domain's (check.md 4.3).
            let erred = self.error_cause(&t).is_some();
            // A materialized sequence takes Int positions. Anonymous range
            // positions convert to Int, but named ones retain their identity.
            let rebased =
                k == Ty::Int && matches!(&t, Ty::Dom(d) if !self.sticky.domains[d].anonymous());
            if rebased || (k != t && !erred && self.is_domain(&k) && self.is_domain(&t)) {
                let (ks, ts) = (self.show(&k), self.show(&t));
                let message = if rebased {
                    format!("this index takes an `Int` position, found `{ts}`")
                } else if ks == ts {
                    format!("array index: {}", self.expected_found(&k, &t))
                } else {
                    format!("a `{ts}` indexes a `[{ks}]` array: index it with a `{ks}`")
                };
                let said = self.fail(i.span, Msg::verdict(cpl_diag::codes::WRONG_DOMAIN, message));
                return TExpr {
                    kind: TK::Error,
                    ty: Ty::Error(said),
                    span: i.span,
                };
            }
        }
        // Keys never wrap (R07.2.17).
        if let TK::Neg(k) = &i.kind {
            if let TK::Int(k) = k.kind {
                self.err(
                    i.span,
                    Msg::verdict(
                        cpl_diag::codes::NEGATIVE_LITERAL_INDEX,
                        format!("`-{k}` is never a key: keys do not wrap; count from `.len`"),
                    ),
                );
            }
        }
        i
    }
    /// `i` fitted to the key `k`: an `Int` becomes a position of a domain key, by the rules
    /// below, and a tuple written in place, as in `g[1, j]`, is fitted part by part to the
    /// product's factors (R04.2.10).
    pub(super) fn fit_key(&mut self, k: &Ty, base: &Ty, mut i: TExpr) -> TExpr {
        let dty = self.shallow(k);
        if let (Ty::Struct(t, fs, _), Ty::Struct(u, _, sets)) = (&dty, self.shallow(&i.ty)) {
            let tuple = u == *t && self.shapes.tuple(fs.len()).as_ref() == Some(t);
            if let TK::Struct(ps) = &mut i.kind {
                if tuple && ps.len() == fs.len() {
                    let ps: Vec<TExpr> = (std::mem::take(ps).into_iter().zip(fs))
                        .map(|(p, f)| self.fit_key(f, base, p))
                        .collect();
                    let ty = Ty::Struct(u, ps.iter().map(|p| p.ty.clone()).collect(), sets);
                    return TExpr {
                        kind: TK::Struct(ps),
                        ty,
                        span: i.span,
                    };
                }
            }
        }
        // An entry or hit reads as its value where a key is wanted, generic `D` too (R06.4.12).
        let have = self.shallow(&i.ty);
        if have != dty && self.reads_by_coerce(&have) && self.reads_over(&have, &dty) {
            return self.coerce(i, k, Why::Checked);
        }
        if have != Ty::Int
            || !matches!(
                dty,
                Ty::Dom(_) | Ty::Param(_) | Ty::Range(..) | Ty::RangeTo(..)
            )
        {
            return i;
        }
        let span = i.span;
        let literal = matches!(i.kind, TK::Int(_))
            || matches!(&i.kind, TK::Neg(x) if matches!(x.kind, TK::Int(_)));
        // A literal into a named domain is a position written as a number: outside it, that
        // is the domain's trap (R04.4.25); any other `Int` is a key out of range (R0101).
        let mut kind = CheckKind::Key;
        // A literal can name a domain position (R04.2.18). A slice keeps its
        // parent's keys and requires an explicit position (R07.4.5).
        if let Ty::Dom(d) = &dty {
            let named = !self.sticky.domains[&d].anonymous();
            if named && literal {
                kind = CheckKind::Domain;
            }
            let view = matches!(*self.shallow_ref(base), Ty::Struct(s, ..)
                if self.items.index_view(s) && self.items.s(s).owned.is_empty());
            if named && (view || !literal) {
                let array = matches!(*self.shallow_ref(base), Ty::Struct(s, ..) if Some(s) == self.array_id());
                let name = self.sticky.domains[&d].name.clone();
                let what = if array {
                    format!("a `[{name}]` array")
                } else {
                    format!("a view keyed by `{name}`")
                };
                self.err(
                    span,
                    Msg::verdict(
                        cpl_diag::codes::WRONG_DOMAIN,
                        format!("an `Int` indexes {what}: write `{name}(i)`"),
                    ),
                );
            }
        }
        self.position(dty, i, kind)
    }
    /// The `@index` fn `s[i]` calls: when `i` is a `Range` and `s` is not keyed by ranges (R07.4.17).
    pub(super) fn index_fn(&mut self, s: &Ty, i: &Ty) -> Option<FnId> {
        if !self.is_range(i) {
            return self.view_fn(s, i);
        }
        if self
            .key_of(s)
            .is_some_and(|k| self.is_range(&k) || self.range_keyed(&k).is_some())
        {
            return None;
        }
        self.index_fn_for(s, 1)
    }
    /// Whether `x` cuts a view, `a[l..r]` over an `a` not keyed by ranges (R07.4.17), rather
    /// than naming a cell: a `mut` argument written so passes the view and lends no cell.
    pub(super) fn cuts_view(&mut self, x: &next::Expr) -> bool {
        if !matches!(x, next::Expr::Index(_)) {
            return false;
        }
        self.probe(|cx| {
            let view = cx.expr_as_typed(x, None);
            cx.view_source(&view).is_some()
        })
    }
    /// The range that converts into the key `k`, one over the domain `k`'s pieces cut, as a
    /// range goes where a `V.ranges` piece is wanted: `t[l..r]` reads that cell rather than
    /// cutting a view (lib/search-dp.md).
    pub(super) fn range_keyed(&mut self, k: &Ty) -> Option<Ty> {
        let (r, Ty::Struct(s, args, _)) = (self.range_struct()?, self.shallow(k)) else {
            return None;
        };
        self.marks.coercion(r, Some(s), false)?;
        self.range_over(args.first()?.clone())
    }
    /// The `@index` fn `s[i]` calls for an `i` that is not one of `s`'s keys: one whose `self`
    /// and key take `s` and `i`, as a grid's row `g[r]` is (R04b.1.12).
    fn view_fn(&mut self, s: &Ty, i: &Ty) -> Option<FnId> {
        if self
            .key_of(s)
            .is_none_or(|k| !self.fit(&k, i).is_err_and(|c| c.is_shape()))
        {
            return None;
        }
        let (marks, items, on) = (self.marks, self.items, self.shallow(s));
        (marks.index_fns(&on).iter().copied()).find(|&f| {
            let fd = items.f(f);
            let mut binds = HashMap::new();
            fd.params.len() == 1
                && (fd.self_ty.as_ref()).is_some_and(|t| self.shape_fits(s, t, &mut binds))
                && self.shape_fits(i, &fd.params[0].ty, &mut binds)
        })
    }
    /// Whether `have` could be the declared `decl`, each of the declaration's params standing for
    /// one type, the first it meets in `binds`; nothing is solved.
    fn shape_fits(&self, have: &Ty, decl: &Ty, binds: &mut HashMap<usize, Ty>) -> bool {
        match (self.shallow(have), decl) {
            (h, Ty::Param(p)) => match binds.get(p) {
                Some(b) => !self.fit(&h, b).is_err_and(|c| c.is_shape()),
                None => {
                    binds.insert(*p, h);
                    true
                }
            },
            (Ty::Struct(x, xs, _), Ty::Struct(y, ys, _)) => {
                x == *y
                    && xs.len() == ys.len()
                    && (xs.iter().zip(ys)).all(|(a, b)| self.shape_fits(a, b, binds))
            }
            (h, t) => !self.fit(&h, t).is_err_and(|c| c.is_shape()),
        }
    }
    /// The key `s[(.., c)]` wants: its product key with each range part a range over that
    /// part's factor (R04.4.11).
    pub(super) fn ranged_key(&mut self, s: &Ty, parts: &[next::Expr]) -> Option<Ty> {
        let ranged = |p: &next::Expr| matches!(unparen(p.clone()), next::Expr::Range(_));
        if !parts.iter().any(ranged) {
            return None;
        }
        let k = self.key_of(s)?;
        let Ty::Struct(t, fs, sets) = self.shallow(&k) else {
            return None;
        };
        if self.shapes.tuple(parts.len()) != Some(t) || fs.len() != parts.len() {
            return None;
        }
        let fs = (parts.iter().zip(fs))
            .map(|(p, f)| {
                if ranged(p) {
                    self.range_over(f)
                } else {
                    Some(f)
                }
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Ty::Struct(t, fs, sets))
    }
    /// `D`, when a bare `..` stands where a `Range<D>` is wanted: all of `D` (R04.4.11).
    pub(super) fn whole_of(&self, want: Option<&Ty>) -> Option<Ty> {
        let w = self.shallow_ref(want?);
        let Ty::Struct(_, a, _) = &w else {
            return None;
        };
        let [d] = &a[..] else {
            return None;
        };
        (self.range_over(d.clone()).as_ref() == Some(w)).then(|| d.clone())
    }
    /// The range type over `k` that the `@index` fns take, where a literal range indexes a
    /// source keyed by `k`, so a range of cuts there is the piece between them (R04.4.4).
    pub(super) fn range_over(&self, k: Ty) -> Option<Ty> {
        (self.range_struct()).map(|r| Ty::Struct(r, vec![k], Vec::new()))
    }
    /// The type of the cell `s[k]` reads, through `Indexed`.
    pub(super) fn cell_of(&mut self, s: &Ty) -> Option<Ty> {
        let rt = self.recv_ty(s);
        match self.read_sig(&rt)?.1 {
            Ty::Ref(t) => Some(*t),
            t => Some(t),
        }
    }
    /// What `s[i]` calls: the method of std's `@operator("[]")` trait (R12.4.5).
    pub(super) fn index_read(&self) -> String {
        let tr =
            (self.syms.get("[]")).and_then(|op| self.rows.operator_traits(op).first().copied());
        tr.and_then(|tr| {
            self.rows
                .operator_method(tr)
                .map(|(n, _)| self.syms.text(n).to_string())
        })
        .unwrap_or_default()
    }
    /// The key and cell types of `rt`'s `Indexed` read.
    fn read_sig(&mut self, rt: &Ty) -> Option<(Ty, Ty)> {
        match self.read_member(rt) {
            Some(decls::Member::Method(m, ts, _)) => {
                let sub = Subst {
                    tys: &ts,
                    sets: &[],
                };
                let f = self.items.f(m);
                Some((sub.ty(&f.params[0].ty), sub.ty(&f.ret)))
            }
            _ => None,
        }
    }
    /// The `at` of `rt`'s `Indexed` impl that reads rather than lends a place.
    fn read_member(&mut self, rt: &Ty) -> Option<decls::Member> {
        let key = (rt.clone(), self.sticky.dom_rows.len());
        if let Some(m) = self.sticky.index_reads.get(&key) {
            return m.clone();
        }
        let m = (self.syms.get(&self.index_read()))
            .and_then(|sym| self.impls().impl_member_by(rt, sym, |f| f.region.is_none()));
        self.sticky.index_reads.insert(key, m.clone());
        m
    }
    /// With more than one read for `rt` (a `Prefix` reads by cut and by position, R07.1.6),
    /// the one whose key `k` fits. A bare `Int` that fits only as an `Int`-range position is
    /// E0320: there a cut is an `Int` too, so the index can't say which it means.
    fn read_member_at(&mut self, rt: &Ty, k: &Ty, span: Span) -> Option<decls::Member> {
        let sym = self.syms.get(&self.index_read())?;
        let choices = self
            .impls()
            .impl_choices(rt, sym, None, |f| f.region.is_none());
        let keyed: Vec<(decls::Member, Ty)> = (choices.into_iter())
            .filter_map(|(_, m)| {
                let decls::Member::Method(f, ts, _) = &m else {
                    return None;
                };
                let sub = Subst { tys: ts, sets: &[] };
                let key = sub.ty(&self.items.f(*f).params[0].ty);
                Some((m, key))
            })
            .collect();
        let int = self.shallow(k) == Ty::Int;
        let mut fit = keyed
            .iter()
            .filter(|(_, key)| !self.fit(key, k).is_err_and(|c| c.is_shape()));
        let found = match (fit.next(), fit.next()) {
            (Some((m, key)), None) => {
                let has_int_cut = keyed
                    .iter()
                    .any(|(_, k)| self.cut_domain(k) == Some(Ty::Int));
                Some((m.clone(), self.shallow(key) != Ty::Int || has_int_cut))
            }
            (Some(_), Some(_)) => None,
            // Every key of an anonymous range is an `Int`, a cut as much as a position: read the
            // position, and say so.
            (None, _) => (keyed.iter())
                .filter(|(_, key)| int && self.int_keyed(key))
                .min_by_key(|(_, key)| self.is_cut(key))
                .map(|(m, _)| (m.clone(), true))
                // An unrelated domain is a mismatch against the position
                // key of a cut table. Report that key at the call.
                .or_else(|| {
                    let d = keyed.iter().find_map(|(_, t)| self.cut_domain(t))?;
                    let (m, _) = keyed.iter().find(|(_, t)| *t == d)?;
                    Some((m.clone(), false))
                }),
        };
        let (m, ambiguous) = found?;
        if int && ambiguous {
            let what = "an `Int` index into a cut table: a position and a cut are both `Int` \
                        here; `pre.cut(k)` folds the first `k`";
            self.err(
                span,
                Msg::verdict(cpl_diag::codes::INT_INDEX_ON_CUT_TABLE, what),
            );
        }
        Some(m)
    }
    /// Anonymous range `d`, when `have` is a cut of `Int` and `want` one of `d`.
    pub(super) fn int_cut_into(&self, have: &Ty, want: &Ty) -> Option<Ty> {
        let d = self.cut_domain(want)?;
        (self.cut_domain(have)? == Ty::Int && self.int_cuts(&d)).then_some(d)
    }
    /// Cut of `Int` `e` as the cut of anonymous range `d` that `want` is, checked to be one.
    pub(super) fn int_cut_as(&mut self, e: TExpr, d: Ty, want: Ty) -> TExpr {
        let span = e.span;
        let x = TExpr {
            kind: TK::Field(Box::new(e), 0),
            ty: Ty::Int,
            span,
        };
        let k = self.cut_ordinal(d, x);
        TExpr {
            kind: TK::Struct(vec![k]),
            ty: want,
            span,
        }
    }
    fn is_cut(&self, t: &Ty) -> bool {
        matches!(*self.shallow_ref(t), Ty::Struct(c, ..)
            if Some(c) == self.role_structs.role_struct(Role::Cuts))
    }
    /// Whether `t` is keyed by bare `Int`s: an anonymous range's positions or its cuts.
    fn int_keyed(&self, t: &Ty) -> bool {
        let t = self.shallow_ref(t);
        if let Ty::Dom(d) = &t {
            return self.sticky.domains[d].anonymous();
        }
        if let Ty::Struct(_, of, _) = &t {
            return self.is_cut(t) && of.first().is_some_and(|d| self.int_keyed(d));
        }
        matches!(t, Ty::Range(..) | Ty::RangeOf(_))
    }
    /// The key type `s[k]` reads at, through `Indexed`.
    pub(super) fn key_of(&mut self, s: &Ty) -> Option<Ty> {
        match self.shallow(s) {
            Ty::Param(p) => (self.bound_traits(p).into_iter())
                .find(|t| {
                    (self.method_in(&self.items.t(t.tr).methods, &self.index_read())).is_some()
                })
                .and_then(|t| t.args.first().cloned()),
            _ => self.read_sig(&self.recv_ty(s)).map(|(k, _)| k),
        }
    }
    /// The `@index` fn taking `arity` range ends that `s[..]` calls: one declared for `s`'s own
    /// type, as a range's sub-range is (R07.2.15), before the one for any indexed `S` (R07.4.6).
    fn index_fn_for(&mut self, s: &Ty, arity: usize) -> Option<FnId> {
        let on = self.shallow(s);
        let own = match on {
            Ty::Struct(sid, ..) => Some(sid),
            _ => None,
        };
        let (marks, items) = (self.marks, self.items);
        let range = self.range_struct();
        let ends = |f: &FnId| {
            let ps = &items.f(*f).params;
            let first = match ps.first().map(|p| &p.ty) {
                Some(Ty::Struct(k, ..)) => Some(*k),
                _ => None,
            };
            ps.len() == arity && first.is_some() && (arity > 1 || first == range)
        };
        let mut any = None;
        for &f in marks.index_fns(&on).iter().filter(|f| ends(f)) {
            match &items.f(f).self_ty {
                Some(Ty::Struct(sid, ..)) => {
                    if Some(*sid) == own {
                        return Some(f);
                    }
                }
                _ => {
                    any.get_or_insert(f);
                }
            }
        }
        any
    }
    /// `s[lo..]`, `s[..hi]`, `s[..=hi]` and `s[..]`: the `@index` fn that takes the two ends, each
    /// optional, and whether `hi` is in (R07.4.6).
    pub(super) fn open_slice(
        &mut self,
        s: TExpr,
        (lo, hi, through): (Option<&next::Expr>, Option<&next::Expr>, bool),
        span: Span,
    ) -> TExpr {
        let key = self.key_of(&s.ty).map(|k| self.shallow(&k));
        // `s[..hi]` with a literal `hi` ends at a cut, so `hi` may be the keys' end (R04.4.25).
        if let (None, Some(h), false, Some(k @ Ty::Dom(_))) = (lo, hi, through, &key) {
            if matches!(unparen(h.clone()), next::Expr::Literal(_))
                && decls::literal_int(h).is_some()
            {
                let f = self.index_fn_for(&s.ty, 1);
                if let (Some(f), Some(rt)) = (f, self.range_over(k.clone())) {
                    let r = self.range_value(None, Some(h), false, None, Some(&rt), span);
                    return self.index_call(f, s, vec![Some(r)], span);
                }
            }
        }
        let lo = lo.map(|e| self.expr(e, key.as_ref()));
        let hi = hi.map(|e| self.expr(e, key.as_ref()));
        // An end that is a cut of the keys: the piece of positions up to or from it (R04.4.8).
        if let Some(k) = key
            .filter(|k| (lo.iter().chain(&hi)).any(|e| self.cut_domain(&e.ty).as_ref() == Some(k)))
        {
            let f = self.index_fn_for(&s.ty, 1);
            let piece = self.cut_piece(lo.clone(), hi.clone(), through, k, span);
            if let (Some(f), Some(r)) = (f, piece) {
                return self.index_call(f, s, vec![Some(r)], span);
            }
        }
        let Some(f) = self.index_fn_for(&s.ty, 3) else {
            let said = self.fail(span, Unbuilt::SliceOpenEnd);
            return TExpr {
                kind: TK::Error,
                ty: Ty::Error(said),
                span,
            };
        };
        let through = TExpr {
            kind: TK::Bool(through),
            ty: Ty::Bool,
            span,
        };
        self.index_call(f, s, vec![lo, hi, Some(through)], span)
    }
    /// `s[..]` as a call of the `@index` fn `f`, whose `self` and params it fits to `s` and
    /// `args`; a left-out argument is `None`.
    pub(super) fn index_call(
        &mut self,
        f: FnId,
        s: TExpr,
        args: Vec<Option<TExpr>>,
        span: Span,
    ) -> TExpr {
        let f = self.fnref(f, Vec::new(), Vec::new(), span);
        let fd = self.items.f(f.decl);
        let sub = Subst {
            tys: &f.targs,
            sets: &f.sets,
        };
        if let Some(st) = &fd.self_ty {
            let st = sub.ty(st);
            self.guide(&s.ty, &st);
        }
        // `self`'s impl settles the key type before an argument's literal could.
        self.oblige(&f, span);
        self.solve();
        let mut out = Vec::new();
        for (k, (a, p)) in args.into_iter().zip(&fd.params).enumerate() {
            let pty = sub.ty(&p.ty);
            let a = match a {
                Some(a) => self.coerce(a, &pty, Why::Param(f.decl, k)),
                None => {
                    let mk = |kind, ty| TExpr { kind, ty, span };
                    let inner = self
                        .optional_of(&pty)
                        .unwrap_or_else(|| Ty::Error(self.unsaid(span)));
                    let no = mk(TK::Bool(false), Ty::Bool);
                    mk(TK::Struct(vec![no, mk(TK::Unset, inner)]), pty)
                }
            };
            out.push(TArg::read(a));
        }
        self.solve();
        let ty = self.ret_ty(&f);
        TExpr {
            kind: TK::Call {
                f,
                recv: Some(Box::new(TArg::read(s))),
                args: out,
            },
            ty,
            span,
        }
    }
}

/// The type a key `e` is first checked against: none for a branching key, which takes its type
/// from its branches, so `par[if c: y else: x]` is a position of `par`'s domain when its branches
/// are; an `Int` otherwise.
pub(super) fn key_hint(e: &next::Expr) -> Option<&'static Ty> {
    let branches = matches!(unparen(e.clone()), next::Expr::If(_) | next::Expr::Match(_));
    (!branches).then_some(&Ty::Int)
}
pub(super) fn unparen(mut e: next::Expr) -> next::Expr {
    while let next::Expr::Paren(p) = &e {
        match p.inner() {
            Some(inner) => e = inner,
            None => break,
        }
    }
    e
}

impl Infer<'_> {
    fn exact_key(&self, e: &TExpr) -> Option<i128> {
        let (lo, hi) = unify::known_range(&self.b.env.let_ranges, &|v| self.var_ty(v), e)?;
        (lo == hi).then_some(i128::from(lo))
    }

    /// A half-open interval of source keys. Follow resolved calls and immutable
    /// bindings so shadowing a name cannot grant a key proof.
    pub(super) fn view_keys(&self, e: &TExpr) -> Option<(i128, i128)> {
        let Ty::Struct(s, args, _) = self.shallow_ref(&e.ty) else {
            return None;
        };
        if let TK::Var(v) = &e.kind {
            if let Some(keys) = self.b.env.held.view_keys.get(v) {
                return Some(*keys);
            }
        }
        if Some(*s) == self.array_id() {
            let domain = self.shallow_ref(args.first()?);
            if let Ty::Range(lo, hi) = domain {
                return Some((i128::from(*lo), i128::from(*hi) + 1));
            }
            let Ty::Dom(id) = domain else { return None };
            let info = self.sticky.domains.get(id)?;
            // The envelope alone says nothing about the length at run time.
            let lo = i128::from(info.within.0?);
            return Some((lo, lo + i128::from(info.count?)));
        }
        if let Some(n) = self.literal_len(e) {
            return Some((0, n as i128));
        }
        let TK::Call { f, recv, args } = &e.kind else {
            return None;
        };
        if !self.items.index_view(*s) {
            return None;
        }
        let (TArg::Value(_, src), params) = (match recv.as_deref() {
            Some(s) => (s, args.as_slice()),
            None => args.split_first()?,
        }) else {
            return None;
        };
        if self.marks.index_fns(&src.ty).contains(&f.decl) {
            return self.cut_keys(src, params);
        }
        let [TArg::Value(_, count)] = params else {
            return None;
        };
        let count = self.exact_key(count)?;
        let (lo, hi) = self.view_keys(src)?;
        let n = count.clamp(0, (hi - lo).max(0));
        let is = |role| self.rows.role_fn(role) == Some(f.decl);
        if is(Role::KeyPrefix) {
            Some((lo, lo + n))
        } else if is(Role::KeySuffix) {
            Some((hi - n, hi))
        } else if is(Role::SkipPrefix) {
            Some((lo + n, hi))
        } else if is(Role::SkipSuffix) {
            Some((lo, hi - n))
        } else {
            None
        }
    }

    /// A closed cut passes a range literal, an open cut two optional
    /// endpoints. Only an omitted endpoint inherits the source boundary.
    fn cut_keys(&self, src: &TExpr, params: &[TArg]) -> Option<(i128, i128)> {
        if let [TArg::Value(_, range)] = params {
            let TK::Call { f, args, .. } = &range.kind else {
                return None;
            };
            if self.rows.role_fn(Role::RangeLiteral) != Some(f.decl) {
                return None;
            }
            let [TArg::Value(_, lo), TArg::Value(_, hi), TArg::Value(_, step), TArg::Value(_, end)] =
                args.as_slice()
            else {
                return None;
            };
            let TK::Bool(inclusive) = end.kind else {
                return None;
            };
            if self.exact_key(step)? != 1 {
                return None;
            }
            return Some((
                self.exact_key(lo)?,
                self.exact_key(hi)? + i128::from(inclusive),
            ));
        }
        let [TArg::Value(_, lo), TArg::Value(_, hi), TArg::Value(_, end)] = params else {
            return None;
        };
        let TK::Bool(inclusive) = end.kind else {
            return None;
        };
        let (first, past) = self.view_keys(src)?;
        let bound = |e: &TExpr, default: i128, inclusive: bool| {
            let TK::Struct(fields) = &e.kind else {
                return None;
            };
            let [flag, value] = fields.as_slice() else {
                return None;
            };
            let TK::Bool(given) = flag.kind else {
                return None;
            };
            if given {
                Some(self.exact_key(value)? + i128::from(inclusive))
            } else {
                Some(default)
            }
        };
        Some((bound(lo, first, false)?, bound(hi, past, inclusive)?))
    }
}
