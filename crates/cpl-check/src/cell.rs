//! Writes through index syntax and the cells `IndexedMut` lends: `s[k] = v`, `s[i].f = v`,
//! `(m[k] ??= []).push(x)`, held in temporaries in evaluation order (R12.4.5, R12.4.6).
use super::call::CallArg;
use super::index::unparen;
use super::member::Called;
use super::*;

/// What runs while a cell is lent: given the cell's name, it adds its statements.
pub(super) type InCell<'a, C> = Box<dyn FnOnce(&mut C, TExpr, &mut Vec<TStmt>) + 'a>;
/// One level of a place's path through lent cells (R12.4.6): the fields read from the cell the
/// level before lends (`s[i].kid[j]`'s `kid`), innermost first, then the keys of the cell
/// this level lends; none for a path that ends on a field (`s[i].cnt`).
pub(super) struct Level {
    pub(super) fields: Vec<(Step, Ty, Span)>,
    pub(super) keys: Vec<TExpr>,
}
/// What runs after a fill and before its place is lent, giving what runs on the place: the
/// arguments of `(m[k] ??= []).push(x)` are read there, then `push` runs on the cell.
pub(super) type Then<'a, C> = Box<dyn FnOnce(&mut C, &mut Vec<TStmt>) -> InCell<'a, C> + 'a>;

fn lends_cell(f: &decls::FnDecl) -> bool {
    matches!(f.region, Some((true, _)))
}

impl Infer<'_> {
    /// `s[k] = v` as `s.set(k, v)` when `s`'s type has an impl of core's `@operator("[]=")`
    /// `recv[k] = v` as a call of the `[]=` method of `recv`'s impl, when it has one; `k` and `v`
    /// are checked against its parameters.
    pub(super) fn index_set(
        &mut self,
        recv: TExpr,
        k: &next::Expr,
        v: &next::Expr,
        at: Span,
    ) -> Option<TExpr> {
        let (m, ts, ss) = self.set_method(&recv.ty)?;
        let args = [k, v].map(CallArg::plain);
        let f = self.fnref(m, ts, ss, at);
        let recv = self.recv_arg(m, recv, at);
        Some(self.call_method(f, recv, None, Some(&args), at, None))
    }
    /// A container whose cell is lent or set to be written: a `let` root has none to lend
    /// (R05.6.3).
    pub(super) fn lent_to_write(&mut self, b: &TExpr, span: Span) -> Result<(), Cause> {
        let cannot = " and cannot be assigned";
        let b = self.view_source(b).unwrap_or(b);
        if let Some(msg) = self.fixed_root(b, cpl_diag::codes::ASSIGN_TO_LET, cannot) {
            return Err(self.fail(span, msg));
        }
        Ok(())
    }
    /// Call the selected `[]=` with both arguments already evaluated.
    pub(super) fn index_set_held(
        &mut self,
        m: (FnId, Vec<Ty>, Vec<SetTy>),
        recv: TExpr,
        k: TExpr,
        v: TExpr,
        at: Span,
    ) -> TExpr {
        if let Err(cause) = self.lent_to_write(&recv, at) {
            return Self::error_said(at, cause);
        }
        let args = vec![TArg::Value(k), TArg::Value(v)];
        self.call_member(recv, m, args, at, false)
    }
    /// A complete array parameter cannot borrow a partial or computed view.
    pub(super) fn array_help(&self, have: &Ty, want: &Ty) -> Option<String> {
        let Ty::Struct(a, ts, _) = want else {
            return None;
        };
        if Some(*a) != self.array_id() || matches!(have, Ty::Struct(s, ..) if s == a) {
            return None;
        }
        let tr = self.rows.role_trait(cpl_items::decls::Role::Indexed)?;
        // Matching the impl head checks only inputs. Its inferred key and
        // element types must fit too, or widening the signature won't help.
        let impls = self.impls();
        let indexed = decls::TraitRef {
            tr,
            args: Vec::new(),
        };
        let chosen = impls.choose(&self.followed(have), &indexed)?;
        let sub = Subst {
            tys: &chosen.binds,
            sets: &[],
        };
        let args = &impls.imp(chosen.imp).trait_.args;
        for (actual, expected) in args.get(..ts.len())?.iter().zip(ts) {
            if self
                .fit(&sub.ty(actual), expected)
                .is_err_and(|c| c.is_shape())
            {
                return None;
            }
        }
        let key = self.show(ts.first()?);
        let cell = self.show(ts.get(1)?);
        Some(format!(
            "use `{}<{key}, {cell}>` to read a view, or build a stored table with a value for every key",
            self.items.t(tr).name
        ))
    }
    /// The `[]=` method of `t`'s impl of the trait that declares the operator.
    pub(super) fn set_method(&mut self, t: &Ty) -> Option<(FnId, Vec<Ty>, Vec<SetTy>)> {
        let tr = *self.rows.operator_traits(self.syms.get("[]=")?).first()?;
        let name = self.syms.text(self.rows.operator_method(tr)?.0);
        let rt = self.recv_ty(t);
        let items = self.items;
        let of_tr = |f: &decls::FnDecl| matches!(f.owner, Some(decls::Owner::Impl(i)) if items.imp(i).trait_.tr == tr);
        let found =
            (self.syms.get(name)).and_then(|sym| self.impls().impl_member_by(&rt, sym, of_tr));
        match found {
            Some(decls::Member::Method(m, ts, ss)) => Some((m, ts, ss)),
            _ => None,
        }
    }
    /// `t[i][j] = v` with `t` a table is E0503: its cell is `t[i, j]` (R01.8.5).
    fn table_point_again(
        &mut self,
        t: &next::Expr,
        i: &next::Expr,
        j: &next::Expr,
        span: Span,
    ) -> Option<Cause> {
        let point = |e: &next::Expr| !matches!(unparen(e.clone()), next::Expr::Range(_));
        if !point(i) || !point(j) {
            return None;
        }
        let probe = self.probe(|cx| cx.expr(t, None));
        if !self.is_table(&probe.ty) {
            return None;
        }
        let first = format!("{}[{}]", self.text(self.at(t)), self.text(self.at(i)));
        let text = cpl_diag::msgs::check::REMOVED_SYNTAX_INDEXES_TWICE_0_3
            .say(&[&first, &self.text(self.at(j))]);
        let help = "all indices go in one pair of brackets: `g[r, c]`, never `g[r][c]`";
        let code = cpl_diag::codes::REMOVED_SYNTAX;
        let said = self.fail_help(span, Msg::verdict(code, text), Some(help.to_string()));
        self.expr(j, None);
        Some(said)
    }
    /// Runs `inner` while `root[k1][k2]..` is lent as a place: each level's cell through the
    /// `at` of its container's `IndexedMut` that lends one (R12.4.6), inside the level before.
    /// `inner` gets the innermost cell; `keys` come from [`Self::hoist_indices`].
    pub(super) fn through_cell(
        &mut self,
        root: TExpr,
        keys: Vec<Level>,
        span: Span,
        out: &mut Vec<TStmt>,
        inner: InCell<'_, Self>,
    ) {
        if self.is_lender(&root) {
            let rest: InCell<'_, Self> =
                Box::new(move |this, cell, out| this.through_cell(cell, keys, span, out, inner));
            return self.through_lender(root, span, out, rest);
        }
        let mut levels = keys.into_iter();
        let Some(first) = levels.next() else {
            return inner(self, root, out);
        };
        let rest: Vec<Level> = levels.collect();
        let root = on_fields(root, &first.fields);
        if first.keys.is_empty() {
            return self.through_cell(root, rest, span, out, inner);
        }
        let Ok(key) = self.level_key(&root.ty, first.keys, span) else {
            return;
        };
        // A range over a lent row cuts a view inside the row's region.
        // A container keyed by ranges still lends an ordinary cell.
        if self.is_range(&key.ty) {
            if let Some(f) = self.index_fn(&root.ty, &key.ty) {
                let view = self.index_call(f, root, vec![Some(key)], span);
                return self.through_cell(view, rest, span, out, inner);
            }
        }
        self.lend_cell(
            root,
            key,
            span,
            out,
            Box::new(move |this, cell, out| this.through_cell(cell, rest, span, out, inner)),
        );
    }
    /// A plain store prefers `[]=`. A compound store prefers a real cell
    /// (maps insert their default on the mutable lookup). Without one, read
    /// once and pass the result of the operation to `[]=` (R01.6.4, W8).
    pub(super) fn cell_set(
        &mut self,
        root: TExpr,
        mut keys: Vec<Level>,
        (op, value, at): (next::AssignOp, TExpr, Span),
        span: Span,
        out: &mut Vec<TStmt>,
    ) {
        let Some(last) = keys.pop() else {
            return;
        };
        let set = move |this: &mut Self, c: TExpr, out: &mut Vec<TStmt>| {
            let c = on_fields(c, &last.fields);
            let Ok(k) = this.level_key(&c.ty, last.keys, span) else {
                return;
            };
            let plain = matches!(op, next::AssignOp::Set);
            if let Some(m) = this
                .set_method(&c.ty)
                .filter(|_| plain || this.cell_lender(&c.ty).is_none())
            {
                let v = if plain {
                    value
                } else {
                    let old = this.elem(c.clone(), k.clone(), at);
                    let ty = old.ty.clone();
                    let result = this.combine(&op, old, value, at);
                    let result = this.coerce(result, &ty, Why::Place(at));
                    this.hold_owned(result, "$update", out)
                };
                out.push(TStmt::Expr(this.index_set_held(m, c, k, v, span)));
                return;
            }
            let assign = move |cx: &mut Self, cell: TExpr, out: &mut Vec<TStmt>| {
                let result = cx.combine(&op, cell.clone(), value, at);
                let v = cx.coerce(result, &cell.ty, Why::Place(at));
                out.push(TStmt::Assign(cell, v))
            };
            this.lend_cell(c, k, span, out, Box::new(assign))
        };
        self.through_cell(root, keys, span, out, Box::new(set));
    }

    fn cell_lender(&self, ty: &Ty) -> Option<decls::Member> {
        let read = self.syms.get(&self.index_read())?;
        self.impls()
            .impl_member_by(self.shallow_ref(ty), read, lends_cell)
    }
    /// One level's key from its parts: `a[x1, ..., xn]` is `a[K(x1, ..., xn)]` for an array
    /// keyed by a struct `K` that takes `n` arguments (decision 409, R04.2.12), and the tuple of
    /// them otherwise, as a product's key takes them (R04.2.11, decision 159).
    pub(super) fn level_key(
        &mut self,
        base: &Ty,
        mut parts: Vec<TExpr>,
        span: Span,
    ) -> Result<TExpr, Cause> {
        if let [_] = &parts[..] {
            return Ok(parts.remove(0));
        }
        let args: Vec<CallArg> = (parts.iter().cloned())
            .map(|p| {
                let at = p.span;
                CallArg::held(None, p, at)
            })
            .collect();
        if let Some(key) = self.ctor_key(base, &args, span) {
            return key;
        }
        let Some(d) = self.shapes.tuple(parts.len()) else {
            return Err(self.unsaid(span));
        };
        let tys = parts.iter().map(|p| p.ty.clone()).collect();
        let sets = (0..self.items.s(d).n_sets)
            .map(|_| self.new_set())
            .collect();
        Ok(TExpr {
            kind: TK::Struct(parts),
            ty: Ty::Struct(d, tys, sets),
            span,
        })
    }
    /// `s[x1, ..., xn]` read: the key [`Self::level_key`] makes, each part checked against
    /// the key's part (`..` parts a range over it, R04.4.11).
    pub(super) fn index_parts(
        &mut self,
        s: &Ty,
        parts: &[next::Expr],
        span: Span,
    ) -> Result<TExpr, Cause> {
        let args: Vec<CallArg> = parts.iter().map(CallArg::plain).collect();
        if let Some(key) = self.ctor_key(s, &args, span) {
            return key;
        }
        let want = match self.ranged_key(s, parts) {
            Some(Ty::Struct(_, fs, _)) => fs,
            _ => Vec::new(),
        };
        let checked = (parts.iter().enumerate())
            .map(|(i, x)| {
                let part = self.expr(x, Some(want.get(i).unwrap_or(&Ty::Int)));
                // Fit scalar positions before selecting a view for a mixed key like g[1, ..].
                match want.get(i) {
                    Some(k) => self.fit_key(k, s, part),
                    None => part,
                }
            })
            .collect();
        let base = Ty::Error(self.unsaid(span));
        self.level_key(&base, checked, span)
    }
    /// The key `K(args)` of an array keyed by a struct `K` that is not a tuple or record; E0303
    /// when `K` takes another number of arguments. `None` for any other key; `Some(Err(..))`
    /// with the cause when the key is an error.
    fn ctor_key(&mut self, s: &Ty, args: &[CallArg], span: Span) -> Option<Result<TExpr, Cause>> {
        let k = self.key_of(s)?;
        let Ty::Struct(sid, targs, sets) = self.shallow(&k) else {
            return None;
        };
        let sd = self.items.s(sid);
        if sd.record || self.shapes.tuple(sd.fields.len()) == Some(sid) {
            return None;
        }
        let takes = (sd.ctor).map_or(sd.fields.len(), |c| self.items.f(c).params.len());
        if takes != args.len() {
            let (ks, n) = (self.show(&k), args.len());
            let msg = format!(
                "{n} indices into a `[{ks}]` array, whose key `{ks}` is built from {takes}"
            );
            let said = self.fail_help(
                span,
                Msg::verdict(cpl_diag::codes::WRONG_ARG_COUNT, msg),
                Some(format!("index it with one key: `[{ks}(...)]`")),
            );
            return Some(Err(said));
        }
        let key = match sd.ctor {
            Some(new) => {
                let f = self.fnref(new, targs, Vec::new(), span);
                self.call_fn(f, None, args, span, Some(&k))
            }
            None => self.construct(sid, targs, sets, args, span, Some(&k)),
        };
        Some(match self.is_error(&key.ty) {
            true => Err(self.error_of(&key.ty, span)),
            false => Ok(key),
        })
    }
    fn not_writable(&mut self, base: &TExpr, span: Span) {
        let why = if self.is_range(&base.ty) {
            let msg = cpl_diag::msgs::check::ASSIGN_INTO_RANGE_IS_A_RANGE_WHICH;
            Msg::verdict(msg.code(), msg.say(&[&self.text(base.span)]))
        } else {
            let shown = self.show(&base.ty);
            Msg::verdict(
                cpl_diag::codes::NOT_INDEXABLE,
                format!("`{shown}` has no `IndexedMut` impl, so `[]` on it is not a place"),
            )
        };
        self.err(span, why);
    }
    /// Runs `inner` while cell `key` of `b` is lent, through the `at` of `b`'s `IndexedMut`
    /// (R12.4.6).
    pub(super) fn lend_cell(
        &mut self,
        b: TExpr,
        key: TExpr,
        span: Span,
        out: &mut Vec<TStmt>,
        inner: InCell<'_, Self>,
    ) {
        let place_bound = self.b.env.place.bound;
        // A cell of a place that was diagnosed is the error: its index is not fitted to it.
        if self.lent_to_write(&b, span).is_err() || self.mentions_error(&b.ty) {
            return;
        }
        let i = self.index_arg(&b.ty, key);
        let rt = self.shallow(&b.ty);
        // A type parameter's cell is lent by the method of its bound; anything else's by its impl.
        let read = &self.index_read();
        let bound = match rt {
            Ty::Param(p) => (self.bound_traits(p).into_iter()).find_map(|tr| {
                let m = self.method_in(&self.items.t(tr.tr).methods, read)?;
                lends_cell(self.items.f(m)).then_some((tr, m))
            }),
            _ => None,
        };
        let (callee, decl, tys, sets) = if let Some((tr, m)) = bound {
            self.reach(m);
            let mut tys = vec![b.ty.clone()];
            tys.extend(tr.args.iter().cloned());
            (Callee::Trait(tr, Sym::of(read)), m, tys, Vec::new())
        } else {
            let Some(decls::Member::Method(m, ts, ss)) = self.cell_lender(&rt) else {
                self.not_writable(&b, span);
                return;
            };
            let f = self.fnref(m, ts, ss, span);
            self.oblige(&f, span);
            self.solve();
            let (decl, tys, sets) = (f.decl, f.targs.clone(), f.sets.clone());
            (Callee::Fn(f), decl, tys, sets)
        };
        let fd = self.items.f(decl);
        let sub = Subst {
            tys: &tys,
            sets: &sets,
        };
        let i = self.coerce(i, &sub.ty(&fd.params[0].ty), Why::Param(decl, 0));
        let elem = sub.ty(&fd
            .region
            .as_ref()
            .map_or_else(|| Ty::Error(self.unsaid(span)), |(_, t)| t.clone()));
        self.b.env.scopes.push(HashMap::new());
        let name = format!("$cell{}", out.len());
        let var = self.temp(&name, elem.clone());
        if let VarRef::Local(l) = var {
            self.b.env.locals[l].mutable = true;
        }
        let mut body = Vec::new();
        let cell = TExpr {
            kind: TK::Var(var),
            ty: elem,
            span,
        };
        inner(self, cell, &mut body);
        self.b.env.scopes.pop();
        out.push(TStmt::Region {
            callee,
            recv: Some(Box::new(TArg::Mut(b))),
            args: vec![TArg::Value(i)],
            var,
            lend: true,
            bound: place_bound,
            body: TExpr {
                kind: TK::Block(body, None),
                ty: Ty::Unit,
                span,
            },
        });
    }
    /// `g[i].m(args)` as a statement, `m` a method that writes its receiver: the indices, then
    /// the arguments, are read once; then `g`'s `IndexedMut` lends cell `i` and `m` runs on it
    /// (R12.4.6). False, with nothing done, for any other statement.
    pub(super) fn cell_method(&mut self, e: &next::Expr, out: &mut Vec<TStmt>) -> bool {
        let next::Expr::Call(c) = e else {
            return false;
        };
        let Some(next::Expr::Field(callee)) = c.callee() else {
            return false;
        };
        let (Some(base), Some(name)) = (callee.base(), callee.name()) else {
            return false;
        };
        if let next::Expr::Filled(fill) = unparen(base.clone()) {
            let (Some(target), Some(value)) = (fill.target(), fill.value()) else {
                return true;
            };
            let (name, name_at, name_id) = (name.text().to_string(), name.span(), Self::tok(&name));
            let span = self.at(e);
            let c = c.clone();
            let then = move |this: &mut Self, out: &mut Vec<TStmt>| -> InCell<'static, Self> {
                let args = this.held_args(&c, out);
                Box::new(move |this: &mut Self, place: TExpr, out: &mut Vec<TStmt>| {
                    let sym = this.syms.get(&name);
                    let called = Called {
                        id: Some(name_id),
                        text: &name,
                        sym,
                        span: name_at,
                    };
                    let v = this.method_on(place, called, &args, span);
                    out.push(TStmt::Expr(v));
                })
            };
            let at = self.at(&fill);
            self.fill_place(&target, &value, at, out, Some(Box::new(then)));
            return true;
        }
        // `s[i].xs.push(x)`: `xs` is a field of the cell `s`'s `IndexedMut` lends.
        let (ix, n) = match unparen(base.clone()) {
            next::Expr::Index(ix) => (ix, 0),
            b => match cell_path(&b) {
                Some(path) => path,
                None => return false,
            },
        };
        if ix.indices().next().is_none() {
            return false;
        }
        let probe = self.probe(|cx| cx.expr_as_typed(&base, None));
        let fields = match (n, lent_fields(&probe, n)) {
            (0, _) => Vec::new(),
            (_, Some(fields)) => fields,
            (_, None) => return false,
        };
        let rt = self.shallow_ref(&probe.ty);
        let writes = match self.member_named(rt, self.syms.get(name.text())) {
            Some(decls::Member::Method(m, ..)) => {
                self.items.f(m).self_mode == SelfMode::Mut || self.facts.writes_cache(m)
            }
            _ => false,
        };
        if !writes || self.view_source(&probe).is_some() {
            return false;
        }
        let Ok((root, mut keys)) = self.hoist_indices(&ix, out) else {
            return true;
        };
        if !fields.is_empty() {
            keys.push(Level {
                fields,
                keys: Vec::new(),
            });
        }
        let args = self.held_args(c, out);
        let (name, name_at, name_id) = (name.text().to_string(), name.span(), Self::tok(&name));
        let span = self.at(e);
        self.through_cell(
            root,
            keys,
            self.at(&ix),
            out,
            Box::new(move |this, cell, out| {
                let v = this.method_on(
                    cell,
                    Called {
                        id: Some(name_id),
                        text: &name,
                        sym: this.syms.get(&name),
                        span: name_at,
                    },
                    &args,
                    span,
                );
                out.push(TStmt::Expr(v));
            }),
        );
        true
    }
    /// A call's arguments, each value read once into a temporary before a cell is lent; a
    /// lambda or a lent place stays as written.
    fn held_args(&mut self, c: &next::CallExpr, out: &mut Vec<TStmt>) -> Vec<CallArg> {
        let written: Vec<next::Arg> = c.args().map(|l| l.args().collect()).unwrap_or_default();
        let mut args = Vec::new();
        for a in &written {
            let a = CallArg::of(a);
            let arg = match a.written() {
                Some(next::Expr::Lambda(_)) | None => a,
                Some(_) if a.mutable => a,
                Some(v) => {
                    let v = v.clone();
                    let held = self.hoist(&v, (None, false), "$arg", out);
                    CallArg::held(a.label, held, a.at)
                }
            };
            args.push(arg);
        }
        args
    }
    /// `recv.m(args)` on a checked receiver whose type declares `m`.
    fn method_on(&mut self, recv: TExpr, name: Called, args: &[CallArg], span: Span) -> TExpr {
        let rt = self.recv_ty(&recv.ty);
        let found = self.member_named(&rt, name.sym);
        let module = self.b.module;
        let hidden = (found.as_ref())
            .and_then(|x| decls::hidden_member(self.items, self.names, x, &rt, name.text, module));
        if let Some((msg, help)) = hidden {
            let said = self.fail_help(name.span, msg, Some(help));
            return Self::error_said(span, said);
        }
        let Some(decls::Member::Method(m, ts, ss)) = found else {
            return self.unsaid_node(span);
        };
        let f = self.fnref(m, ts, ss, span);
        let targs = f.targs.clone();
        self.resolve_member(name, Resolution::Method { fn_: m, targs });
        let recv = self.recv_arg(m, recv, span);
        self.call_method(f, recv, None, Some(args), span, None)
    }
    /// The root of `target`, checked as a place, and each level's keys, outer first, each read
    /// once into a temporary before any cell is lent, so `p[r] = p[p[r]]` reads `p` before
    /// writing it (R12.4.6). The cause when `target` is an error and nothing more is to be done.
    pub(super) fn hoist_indices(
        &mut self,
        target: &next::IndexExpr,
        out: &mut Vec<TStmt>,
    ) -> Result<(TExpr, Vec<Level>), Cause> {
        let span = self.at(target);
        let Some(base) = target.base().map(unparen) else {
            return Err(Cause::Parse(self.b.item.at(span)));
        };
        let idx: Vec<next::Expr> = target.indices().collect();
        let mut fields = Vec::new();
        let (root, mut keys) = match &base {
            next::Expr::Index(_) if self.cuts_view(&base) => (self.place(&base), Vec::new()),
            next::Expr::Index(inner) => {
                let i2: Vec<next::Expr> = inner.indices().collect();
                if let (Some(t), [i2], [j]) = (inner.base(), &i2[..], &idx[..]) {
                    if let Some(said) = self.table_point_again(&t, i2, j, span) {
                        return Err(said);
                    }
                }
                self.hoist_indices(inner, out)?
            }
            b => {
                // `s[i].kid[j]`: `kid` is a field of the cell `s`'s `IndexedMut` lends.
                let lent = cell_path(b).and_then(|(inner, n)| {
                    let probe = self.probe(|cx| cx.expr_as_typed(b, None));
                    Some((inner, lent_fields(&probe, n)?))
                });
                match lent {
                    Some((inner, path)) => {
                        fields = path;
                        self.hoist_indices(&inner, out)?
                    }
                    None if matches!(b, next::Expr::Call(_)) => (self.lender_root(b)?, Vec::new()),
                    None => self
                        .projected_lender(b)
                        .unwrap_or_else(|| (self.place(b), Vec::new())),
                }
            }
        };
        // The root's own key is made and fitted to it before it is held: a tuple written in
        // place (R04.2.10), or the parts of a struct key (decision 409).
        let root_level = keys.is_empty() && !self.mentions_error(&root.ty);
        let level = match &idx[..] {
            [i] if root_level && matches!(unparen(i.clone()), next::Expr::Tuple(_)) => {
                let v = self.expr(i, Some(&Ty::Int));
                let v = self.index_arg(&root.ty, v);
                vec![self.hold(v, "$idx", out)]
            }
            [_, _, ..] if root_level => {
                let k = self.index_parts(&root.ty, &idx, span)?;
                let k = self.index_arg(&root.ty, k);
                vec![self.hold(k, "$key", out)]
            }
            _ => (idx.iter())
                .map(|i| self.hoist(i, (super::index::key_hint(i), false), "$idx", out))
                .collect(),
        };
        keys.push(Level {
            fields,
            keys: level,
        });
        Ok((root, keys))
    }
    /// `e` read once into a temporary; with `copy`, a copy of its own, so it borrows no place a
    /// later write changes. A name or a literal reads the same later, so it is read where used.
    pub(super) fn hoist(
        &mut self,
        e: &next::Expr,
        (want, copy): (Option<&Ty>, bool),
        what: &str,
        out: &mut Vec<TStmt>,
    ) -> TExpr {
        let v = self.expr(e, want);
        // A hit read as its value must finish that read before the destination
        // cell is lent, even when the hit is a name (R01.6.4). Keep the original
        // expression for other conversions and their diagnostics at the write.
        let v = if let Some(t) = want.filter(|_| copy && self.reads_by_coerce(&v.ty)) {
            let have = self.shallow(&v.ty);
            let to = self.shallow(t);
            match self.read_row(&have, v, &to, Want::bare(t)) {
                Ok(read) => return self.hold_owned(read, what, out),
                Err(v) => *v,
            }
        } else {
            v
        };
        if matches!(
            unparen(e.clone()),
            next::Expr::Name(_) | next::Expr::Literal(_)
        ) {
            return v;
        }
        if copy {
            return self.hold_owned(v, what, out);
        }
        self.hold(v, what, out)
    }

    fn hold_owned(&mut self, v: TExpr, what: &str, out: &mut Vec<TStmt>) -> TExpr {
        let (ty, span) = (v.ty.clone(), v.span);
        let kind = TK::Owned(Box::new(v));
        self.hold(TExpr { kind, ty, span }, what, out)
    }
    /// A binding the checker makes for its own use: no suggestion or fix names it.
    pub(super) fn temp(&mut self, role: &str, ty: Ty) -> VarRef {
        let v = self.bind(role, ty);
        if let Some(row) = self.row_mut(v) {
            (row.synthetic, row.temp) = (true, true);
        }
        v
    }
    /// `v` held in a new temporary, read as that temporary.
    pub(super) fn hold(&mut self, v: TExpr, what: &str, out: &mut Vec<TStmt>) -> TExpr {
        let name = format!("{what}{}", out.len());
        let (ty, span) = (v.ty.clone(), v.span);
        let t = self.temp(&name, ty.clone());
        out.push(TStmt::Let(t, v));
        TExpr {
            kind: TK::Var(t),
            ty,
            span,
        }
    }
}

/// One step of a path into a cell: a field, or the payload `x!` proves present (decision 776).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Field(usize),
    Unwrap,
}

/// `s[k].f!.g`: the indexing a path starts from, and how many steps the path takes.
pub(super) fn cell_path(e: &next::Expr) -> Option<(next::IndexExpr, usize)> {
    match projection(e)? {
        (next::Expr::Index(ix), n) => Some((ix, n)),
        _ => None,
    }
}

/// The root of a nonempty path of field and payload projections.
pub(super) fn projection(e: &next::Expr) -> Option<(next::Expr, usize)> {
    let (mut at, mut n) = (unparen(e.clone()), 0);
    loop {
        at = if let next::Expr::Field(f) = &at {
            unparen(f.base()?)
        } else if let next::Expr::Unwrap(u) = &at {
            unparen(u.inner()?)
        } else {
            break;
        };
        n += 1;
    }
    (n > 0).then_some((at, n))
}

/// The `n` steps `probe` (a checked `s[k].f!.g`) takes, innermost first, when the cell they
/// start from is one an `IndexedMut` lends rather than a slot of a name's storage.
pub(super) fn lent_fields(probe: &TExpr, n: usize) -> Option<Vec<(Step, Ty, Span)>> {
    let (mut at, mut fields) = (probe, Vec::new());
    loop {
        let (step, b) = if let TK::Field(b, i) = &at.kind {
            (Step::Field(*i), b)
        } else if let TK::Unwrapped(b) = &at.kind {
            (Step::Unwrap, b)
        } else {
            break;
        };
        fields.push((step, at.ty.clone(), at.span));
        at = b;
    }
    fields.reverse();
    let lent = !matches!(at.kind, TK::Slot(..) | TK::Var(_) | TK::Error);
    (lent && fields.len() == n).then_some(fields)
}

/// `cell` with the steps `path` (innermost first) taken from it.
pub(super) fn on_fields(cell: TExpr, path: &[(Step, Ty, Span)]) -> TExpr {
    (path.iter()).fold(cell, |b, (step, ty, span)| TExpr {
        kind: match step {
            Step::Field(i) => TK::Field(Box::new(b), *i),
            Step::Unwrap => TK::Unwrapped(Box::new(b)),
        },
        ty: ty.clone(),
        span: *span,
    })
}

/// Whether `e` names storage a mutable method can write: `s.slot!.push(v)` writes the payload
/// of a named optional (decision 776).
/// A field of a temporary (`mk().key`) is no place: a write to it writes nothing (R3).
pub(super) fn named_place(e: &TExpr) -> bool {
    fn rooted(e: &TExpr) -> bool {
        if let TK::Field(b, _) | TK::Slot(b, _) | TK::Payload(b, _) | TK::Unwrapped(b) = &e.kind {
            return rooted(b);
        }
        matches!(e.kind, TK::Var(_))
    }
    if let TK::Field(b, _) | TK::Unwrapped(b) = &e.kind {
        return rooted(b);
    }
    matches!(e.kind, TK::Var(_))
}

impl Infer<'_> {
    /// The payload place `n` `!`s take of `cell`: `mut m[i]!` (decision 776).
    pub(super) fn payloads(&mut self, cell: TExpr, n: usize) -> TExpr {
        (0..n).fold(cell, |c, _| {
            let ty = (self.optional_of(&c.ty))
                .unwrap_or_else(|| Ty::Error(self.error_of(&c.ty, c.span)));
            let span = c.span;
            TExpr {
                kind: TK::Unwrapped(Box::new(c)),
                ty,
                span,
            }
        })
    }
}
