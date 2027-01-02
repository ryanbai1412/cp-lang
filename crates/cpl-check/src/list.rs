//! Lists a program writes, literals and comprehensions (R01.8.1), and map literals (R01.4.5).
use super::*;
use cpl_items::decls::Role;
use cpl_ty::ty::Cause;

/// A list being filled: the local holding it, its element type, and the `@literal("[]")`
/// trait and fn it is pushed onto through.
#[derive(Clone)]
pub(super) struct Filling {
    read: TExpr,
    elem: Ty,
    tr: decls::TraitRef,
    push: String,
}

// A propagated error or a block that leaves the walk can avoid almost
// all pushes, even when the written upper bound is enormous.
fn exits_early(body: &TExpr) -> bool {
    let mut exits = false;
    body.each(&mut |e| {
        if let TK::Block(stmts, _) = &e.kind {
            exits |= stmts
                .iter()
                .any(|s| matches!(s, TStmt::Return(_) | TStmt::Break | TStmt::Continue));
        }
    });
    exits
}

fn room(n: usize, span: Span) -> TExpr {
    TExpr {
        kind: TK::Int(n as i64),
        ty: Ty::Int,
        span,
    }
}

impl Infer<'_> {
    /// The `@role(list)` struct, or the diagnostic that none fills it.
    pub(super) fn list_made(&mut self, span: Span) -> Result<StructId, Cause> {
        let list = self.role_structs.role_struct(Role::List);
        list.ok_or_else(|| self.fail(span, Msg::internal("no struct is filling `@role(list)`")))
    }
    /// Construct the expected literal type or a list of its element type (R01.8.8).
    /// Only a literal (`$list`) promises exactly `room` pushes. Other builders
    /// can pass a capacity hint computed at run time.
    fn new_list(
        &mut self,
        name: &str,
        want: Option<&Ty>,
        span: Span,
    ) -> Result<(Filling, impl FnOnce(TExpr) -> TStmt), Cause> {
        let list = self.list_made(span)?;
        let tr = (self.syms.get("[]")).and_then(|op| self.rows.literal_trait(op));
        let fns = tr.map(|tr| self.methods.trait_fns(tr)).unwrap_or_default();
        let (Some(tr), [(new, nf), (push, pf), ..]) = (tr, &fns[..]) else {
            return Err(self.fail(
                span,
                Msg::internal("no trait marked `@literal(\"[]\")` with two fns"),
            ));
        };
        let (new, push) = (
            self.items.text(*new).to_string(),
            self.items.text(*push).to_string(),
        );
        self.reach(*nf);
        self.reach(*pf);
        let own = match want.map(|w| self.shallow(w)) {
            Some(t @ Ty::Struct(s, ..))
                if s != list
                    && Some(s) != self.array_id()
                    && (self.impls().impls_fitting(tr, &t))
                        .any(|im| matches!(&im.for_, Ty::Struct(f, ..) if *f == s)) =>
            {
                Some(t)
            }
            _ => None,
        };
        let elem = match want.map(|w| self.shallow(w)) {
            _ if own.is_some() => None,
            Some(Ty::Struct(d, ts, _)) if d == list => Some(ts[0].clone()),
            // A literal where `[K]T` is expected becomes one, so its elements are `T`s; when `T`
            // is a list the literal may be that `T` filling every cell (R04.8.10), so it waits.
            Some(Ty::Struct(d, ts, _))
                if Some(d) == self.array_id()
                    && !matches!(ts.last().map(|t| self.shallow(t)), Some(Ty::Struct(l, ..)) if l == list) =>
            {
                ts.last().cloned()
            }
            _ => None,
        };
        let elem = elem.unwrap_or_else(|| self.new_ty(VarKind::Element, span));
        let lty = own.unwrap_or_else(|| Ty::Struct(list, vec![elem.clone()], Vec::new()));
        let tr = decls::TraitRef {
            tr,
            args: vec![elem.clone()],
        };
        self.owe(lty.clone(), tr.clone(), span, Origin::Bound);
        let tmp = self.temp(name, lty.clone());
        let read = TExpr {
            kind: TK::Var(tmp),
            ty: lty.clone(),
            span,
        };
        // The loop determines the capacity of a comprehension only after
        // its body has been checked against the element type.
        let ctx = self.trait_ctx(tr.tr, &new);
        let method = Sym::of(&new);
        let filling = Filling {
            read,
            elem,
            tr: tr.clone(),
            push,
        };
        let init = move |room| {
            let kind = TK::CallTrait {
                ctx,
                tr,
                method,
                recv: None,
                self_ty: Box::new(lty.clone()),
                targs: Box::new([]),
                sets: Box::default(),
                args: vec![TArg::read(room)],
            };
            TStmt::Let(
                tmp,
                TExpr {
                    kind,
                    ty: lty,
                    span,
                },
            )
        };
        Ok((filling, init))
    }

    /// `x` pushed onto the list being filled.
    fn push_onto(&mut self, l: &Filling, x: &next::Expr, span: Span) -> TExpr {
        let v = self.expr_for(x, Some(Want::new(&l.elem, Why::Elem)));
        self.push_value(l, v, span)
    }
    /// The checked `v` pushed onto the list being filled.
    fn push_value(&mut self, l: &Filling, v: TExpr, span: Span) -> TExpr {
        let v = self.read_at_open(v, &l.elem);
        // Every element flows into the list, so its fns share one set, not the first one's.
        if matches!(self.shallow_ref(&l.elem), Ty::Var(_)) {
            let j = self.join_ty(&v.ty);
            self.guide(&l.elem, &j);
        }
        let v = self.coerce(v, &l.elem, Why::Elem);
        TExpr {
            kind: TK::CallTrait {
                ctx: self.trait_ctx(l.tr.tr, &l.push),
                tr: l.tr.clone(),
                method: Sym::of(&l.push),
                recv: Some(Box::new(TArg::Mut(l.read.clone()))),
                self_ty: Box::new(l.read.ty.clone()),
                targs: Box::new([]),
                sets: Box::default(),
                args: vec![TArg::read(v)],
            },
            ty: Ty::Unit,
            span,
        }
    }

    /// `[a, b]`: `with_room(2)` and a `push` per element (R01.8.8).
    pub(super) fn list_literal(
        &mut self,
        xs: &[next::Expr],
        want: Option<&Ty>,
        span: Span,
    ) -> TExpr {
        let cells = self.cells_wanted(xs, want);
        let want = cells.as_ref().or(want);
        self.b.env.scopes.push(HashMap::new());
        let e = match self.new_list("$list", want, span) {
            Ok((l, init)) => {
                let mut stmts = vec![init(room(xs.len(), span))];
                for x in xs {
                    let push = self.push_onto(&l, x, span);
                    stmts.push(TStmt::Expr(push));
                }
                filled(stmts, l, span)
            }
            Err(said) => Self::error_said(span, said),
        };
        self.b.env.scopes.pop();
        e
    }

    /// A list of the checked `vs`, as a literal of them is.
    pub(super) fn list_of(&mut self, vs: Vec<TExpr>, span: Span) -> TExpr {
        match self.new_list("$list", None, span) {
            Ok((l, init)) => {
                let mut stmts = vec![init(room(vs.len(), span))];
                for v in vs {
                    let push = self.push_value(&l, v, span);
                    stmts.push(TStmt::Expr(push));
                }
                filled(stmts, l, span)
            }
            Err(said) => Self::error_said(span, said),
        }
    }

    /// Where `[K]List<E>` is wanted a literal is one list per cell, unless each element could be
    /// an `E`, making it one `List<E>` that fills every cell (R04.8.10).
    fn cells_wanted(&self, xs: &[next::Expr], want: Option<&Ty>) -> Option<Ty> {
        let (list, array) = (self.role_structs.role_struct(Role::List)?, self.array_id()?);
        let Ty::Struct(a, ts, _) = self.shallow(want?) else {
            return None;
        };
        let cell = ts.last().filter(|_| a == array)?.clone();
        let Ty::Struct(l, es, _) = self.shallow(&cell) else {
            return None;
        };
        let fill = xs
            .iter()
            .all(|x| es.first().is_none_or(|e| self.could_be(x, e)));
        (l == list && !fill).then(|| Ty::Struct(list, vec![cell], Vec::new()))
    }
    /// Whether `x` could be a `t`: a list literal is one only when `t` is a list or an array.
    fn could_be(&self, x: &next::Expr, t: &Ty) -> bool {
        let mut x = x.clone();
        while let next::Expr::Paren(p) = &x {
            match p.inner() {
                Some(inner) => x = inner,
                None => return true,
            }
        }
        let next::Expr::List(ys) = &x else {
            return true;
        };
        match self.shallow(t) {
            Ty::Struct(d, ts, _)
                if Some(d) == self.role_structs.role_struct(Role::List)
                    || Some(d) == self.array_id() =>
            {
                (ys.elems()).all(|y| ts.last().is_none_or(|e| self.could_be(&y, e)))
            }
            Ty::Struct(..)
            | Ty::Int
            | Ty::Dom(_)
            | Ty::Bool
            | Ty::Char
            | Ty::F64
            | Ty::U64
            | Ty::I128 => false,
            t => !t.is_int_range(),
        }
    }

    /// `[e for p in s if c, q in t]` and the generator `(e for ..)`: a new list, then the loop
    /// its clauses write, outermost first, each condition an `if` around the rest, pushing `e`
    /// innermost (R01.8.1).
    pub(super) fn comp_of(
        &mut self,
        body: Option<next::Expr>,
        clauses: Vec<next::CompClause>,
        want: Option<&Ty>,
        span: Span,
    ) -> TExpr {
        let Some(body) = body else {
            return self.unread(span);
        };
        self.b.env.scopes.push(HashMap::new());
        let e = match self.new_list("$comp", want, span) {
            Ok((l, init)) => {
                let mut walk = Vec::new();
                let push = |cx: &mut Self, _: &[VarRef]| TStmt::Expr(cx.push_onto(&l, &body, span));
                self.comp_clauses(&clauses, None, &push, span, &mut walk);
                self.fill_walked_error(&l, &walk);
                let mut stmts = Vec::new();
                let hint = self.counted_room(&l, &clauses, &mut walk, &mut stmts);
                stmts.push(init(hint.unwrap_or_else(|| room(0, span))));
                stmts.extend(walk);
                filled(stmts, l, span)
            }
            Err(said) => Self::error_said(span, said),
        };
        self.close_scope(span);
        e
    }
    /// A single unfiltered counted walk pushes once per position. Save
    /// the bounds in source order for both allocation and the loop. A custom
    /// literal constructor can observe its hint and must still receive zero.
    fn counted_room(
        &mut self,
        list: &Filling,
        clauses: &[next::CompClause],
        walk: &mut [TStmt],
        pre: &mut Vec<TStmt>,
    ) -> Option<TExpr> {
        let [clause] = clauses else { return None };
        let [TStmt::For(_, lo, hi, body, inclusive)] = walk else {
            return None;
        };
        if clause.filters().next().is_some()
            || !matches!(&list.read.ty, Ty::Struct(d, ..) if Some(*d) == self.role_structs.role_struct(Role::List))
            || exits_early(body)
        {
            return None;
        }
        // Both 0..n and 1..=n need n slots. List.reserve ignores
        // nonpositive hints, including those from reversed ranges.
        let direct = matches!(lo.kind, TK::Int(k) if k == i64::from(*inclusive));
        if !direct {
            // A hint must never introduce an overflow, even for an empty
            // walk. Check both extremes before emitting any arithmetic.
            let (first, last) = self.count_bound(lo)?;
            let (low, high) = self.count_bound(hi)?;
            low.checked_sub(last)?;
            high.checked_sub(first)?
                .checked_add(i64::from(*inclusive))?;
            let start = std::mem::replace(lo, room(0, lo.span));
            *lo = self.hold(start, "$start", pre);
        }
        let span = hi.span;
        let end = std::mem::replace(hi, room(0, span));
        *hi = self.hold(end, "$count", pre);
        if direct {
            return Some(hi.clone());
        }
        let int = |op, a, b| TExpr {
            kind: TK::Bin(op, Box::new(a), Box::new(b)),
            ty: Ty::Int,
            span,
        };
        let width = int(BinOp::Sub, hi.clone(), lo.clone());
        Some(if *inclusive {
            int(BinOp::Add, width, room(1, span))
        } else {
            width
        })
    }
    fn count_bound(&self, e: &TExpr) -> Option<(i64, i64)> {
        let facts = &self.b.env.let_ranges;
        if let TK::Var(v) = e.kind {
            let ty = self.var_ty(v);
            if let Ty::RangeOf(r) = ty {
                let range = self.range_info(&r);
                return Some((facts.get(&range.lo?)?.0, facts.get(&range.hi?)?.1));
            }
            if let Some(bounds) = ty.proven() {
                return Some(bounds);
            }
        }
        unify::known_range(facts, &|v| self.var_ty(v), e)
    }

    /// A table's fill, `[D] k => e`: a new list, then `body` pushed for each element of the
    /// checked `walk`, its parts bound by `pats`, as a comprehension's one clause would.
    pub(super) fn fill_over(
        &mut self,
        pats: &[next::Pattern],
        walk: TExpr,
        room: TExpr,
        body: impl FnOnce(&mut Self, &Ty) -> TExpr,
        want: Option<&Ty>,
        span: Span,
    ) -> TExpr {
        self.b.env.scopes.push(HashMap::new());
        let e = match self.new_list("$fill", want, span) {
            Ok((l, init)) => {
                let mut stmts = vec![init(room)];
                let each = |cx: &mut Self, out: &mut Vec<TStmt>| {
                    let v = body(cx, &l.elem);
                    let push = cx.push_value(&l, v, span);
                    out.push(TStmt::Expr(push));
                };
                self.for_over(pats, walk, each, span, &mut stmts);
                self.fill_walked_error(&l, &stmts);
                filled(stmts, l, span)
            }
            Err(said) => Self::error_said(span, said),
        };
        self.close_scope(span);
        e
    }
    /// A fill whose walk was an error never reached its body: its elements are that error's.
    fn fill_walked_error(&mut self, l: &Filling, stmts: &[TStmt]) {
        let walked = stmts.iter().find_map(|s| {
            let TStmt::Expr(e) = s else { return None };
            matches!(e.kind, TK::Error)
                .then(|| self.top_error(&e.ty))
                .flatten()
        });
        if let Some(cause) = walked {
            self.fail_open(&l.elem, &cause);
        }
    }
    /// Nested clauses in source order. Only the innermost statement differs
    /// between pushing into a collection and yielding to a consumer.
    pub(super) fn comp_clauses(
        &mut self,
        clauses: &[next::CompClause],
        mut keys: Option<&mut Vec<VarRef>>,
        emit: &dyn Fn(&mut Self, &[VarRef]) -> TStmt,
        span: Span,
        out: &mut Vec<TStmt>,
    ) {
        let Some((c, rest)) = clauses.split_first() else {
            out.push(emit(self, keys.map_or(&[], |v| v.as_slice())));
            return;
        };
        let (Some(pat), Some(iter)) = (c.pattern(), c.iter()) else {
            return;
        };
        let conds: Vec<next::Condition> = c.filters().collect();
        self.for_loop(
            &pat,
            &iter,
            |cx, out| {
                // Capture the bindings before a filter or a later clause can shadow them.
                let Some(vars) = keys.as_deref_mut() else {
                    return cx.comp_filters(&conds, rest, None, emit, span, out);
                };
                let outer = vars.len();
                let mut names = Vec::new();
                cpl_syntax::visit::pattern_names(&pat, &mut names);
                vars.extend(names.iter().filter_map(|n| cx.lookup(n).map(|(v, _)| v)));
                cx.comp_filters(&conds, rest, Some(vars), emit, span, out);
                vars.truncate(outer);
            },
            span,
            out,
        );
    }
    /// A clause's conditions, each an `if` around the rest.
    fn comp_filters(
        &mut self,
        conds: &[next::Condition],
        rest: &[next::CompClause],
        keys: Option<&mut Vec<VarRef>>,
        emit: &dyn Fn(&mut Self, &[VarRef]) -> TStmt,
        span: Span,
        out: &mut Vec<TStmt>,
    ) {
        match conds.split_first() {
            None => self.comp_clauses(rest, keys, emit, span, out),
            Some((c, more)) => self.if_then(
                c,
                |cx, out| cx.comp_filters(more, rest, keys, emit, span, out),
                span,
                out,
            ),
        }
    }
}

fn filled(stmts: Vec<TStmt>, l: Filling, span: Span) -> TExpr {
    let ty = l.read.ty.clone();
    TExpr {
        kind: TK::Block(stmts, Some(Box::new(l.read))),
        ty,
        span,
    }
}

impl Infer<'_> {
    /// `[k: v, ..]`: a new map, of the struct `want` names when it has a `new()` and else of the
    /// `@role(map)` one, and each entry written through its `IndexSet` (R01.4.5).
    pub(super) fn map_literal(
        &mut self,
        m: &next::MapExpr,
        want: Option<&Ty>,
        span: Span,
    ) -> TExpr {
        // A struct a map literal can start empty: a `new()`, or a default for every field.
        let empty = |d: StructId| {
            let sd = self.items.s(d);
            match sd.ctor {
                Some(c) => self.items.f(c).params.is_empty(),
                None => sd.defaults.iter().all(Option::is_some),
            }
        };
        let (sid, targs, sets) = match want.map(|w| self.shallow(w)) {
            Some(Ty::Struct(d, ts, ss)) if empty(d) => (d, ts, ss),
            _ => match self
                .role_structs
                .role_struct(Role::Map)
                .filter(|&d| empty(d))
            {
                Some(d) => {
                    let sd = self.items.s(d);
                    let (n, m) = (sd.generics.len(), sd.n_sets);
                    let targs = self.new_targs(Generic::Struct(d), 0, n, span);
                    (d, targs, (0..m).map(|_| self.new_set()).collect())
                }
                None => {
                    let said =
                        self.fail(span, Msg::internal("no `@role(map)` struct starts empty"));
                    return Self::error_said(span, said);
                }
            },
        };
        let ty = Ty::Struct(sid, targs.clone(), sets.clone());
        let mk = |kind, ty| TExpr { kind, ty, span };
        let new = match self.items.s(sid).ctor {
            Some(c) => {
                let f = self.fnref(c, targs, sets, span);
                mk(
                    TK::Call {
                        f,
                        recv: None,
                        args: vec![],
                    },
                    ty.clone(),
                )
            }
            None => self.construct(sid, targs, sets, &[], span, None),
        };
        self.b.env.scopes.push(HashMap::new());
        let var = self.temp("$map", ty.clone());
        if let Some(r) = self.row_mut(var) {
            r.mutable = true;
        }
        let mut stmts = vec![TStmt::Let(var, new)];
        for entry in m.entries() {
            let (Some(k), Some(v)) = (entry.key(), entry.value()) else {
                continue;
            };
            let recv = mk(TK::Var(var), ty.clone());
            let Some(set) = self.index_set(recv, &k, &v, span) else {
                let t = self.show(&ty);
                let text = format!("a map literal builds a `{t}`, which has no `[]=` write");
                self.err(span, Msg::verdict(cpl_diag::codes::TYPE_MISMATCH, text));
                break;
            };
            stmts.push(TStmt::Expr(set));
        }
        self.b.env.scopes.pop();
        mk(
            TK::Block(stmts, Some(Box::new(mk(TK::Var(var), ty.clone())))),
            ty,
        )
    }
}

impl Infer<'_> {
    /// A domain's size is a hidden variable next to its declaration.
    pub(super) fn array_id(&self) -> Option<StructId> {
        self.role_structs.role_struct(decls::Role::Array)
    }
    /// `Array.filled(v)` through the trait marked `@literal("[;]")`: `var a: [V]Int = 0` (R01.6.1).
    pub(super) fn fill(&mut self, v: TExpr, array: Ty, span: Span, why: Why) -> TExpr {
        let Ty::Struct(_, ts, _) = &array else {
            return v;
        };
        let elem = ts[1].clone();
        // `[V][W]Int = 0` fills each row with a filled `[W]Int`.
        let row =
            matches!(*self.shallow_ref(&elem), Ty::Struct(d, ..) if Some(d) == self.array_id());
        let v = if row && self.fit(&v.ty, &elem).is_err_and(|c| c.is_shape()) {
            self.fill(v, elem.clone(), span, why)
        } else {
            v
        };
        let v = self.coerce(v, &elem, why);
        let tr = (self.syms.get("[;]")).and_then(|op| self.rows.literal_trait(op));
        let fns = tr.map(|tr| self.methods.trait_fns(tr)).unwrap_or_default();
        let (Some(tr), Some(&(n, m))) = (tr, fns.first()) else {
            let msg = Msg::internal("no trait is marked `@literal(\"[;]\")`");
            self.err(span, msg);
            return v;
        };
        let n = self.items.text(n);
        self.reach(m);
        let tr = decls::TraitRef {
            tr,
            args: vec![elem],
        };
        let o = (
            array.clone(),
            tr.clone(),
            self.b.item.at(span),
            Origin::Bound,
        );
        self.b.close.obligations.push(o);
        let kind = TK::CallTrait {
            ctx: self.trait_ctx(tr.tr, n),
            tr,
            method: Sym::of(n),
            recv: None,
            self_ty: Box::new(array.clone()),
            targs: Box::new([]),
            sets: Box::default(),
            args: vec![TArg::read(v)],
        };
        TExpr {
            kind,
            ty: array,
            span,
        }
    }
}

impl Infer<'_> {
    /// The element count of `e` when it is a list literal, as the checker builds one.
    pub(super) fn literal_len(&self, e: &TExpr) -> Option<usize> {
        let TK::Block(stmts, Some(read)) = &e.kind else {
            return None;
        };
        let (Some(TStmt::Let(made, init)), TK::Var(v)) = (stmts.first(), &read.kind) else {
            return None;
        };
        // A literal's list is made with room for each element, then has each pushed.
        let TK::CallTrait { tr, args, .. } = &init.kind else {
            return None;
        };
        let [TArg::Value(
            _,
            TExpr {
                kind: TK::Int(room),
                ..
            },
        )] = &args[..]
        else {
            return None;
        };
        let literal = (self.syms.get("[]")).and_then(|op| self.rows.literal_trait(op));
        let pushes = usize::try_from(*room).ok()?;
        let pushed = stmts[1..].iter().all(|s| matches!(s, TStmt::Expr(_)));
        (made == v && literal == Some(tr.tr) && pushed && stmts.len() == pushes + 1)
            .then_some(pushes)
    }
}
