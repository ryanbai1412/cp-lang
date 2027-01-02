//! Lent views and the lending conversions at read-only parameters.

use super::call::{ArgValue, CallArg};
use super::formal::Formal;
use super::index::unparen;
use super::*;

/// Compare fields from the root, stopping at the first cell or variant as
/// ownership does. A path overlaps its ancestors, but never its siblings.
fn place_path(mut place: &TExpr) -> Option<(&VarRef, Vec<usize>)> {
    let mut fields = Vec::new();
    loop {
        if let TK::Var(root) = &place.kind {
            fields.reverse();
            return Some((root, fields));
        }
        if let Some((step, parent)) = place.projection() {
            fields.push(match step {
                super::cell::Step::Field(i) => i,
                super::cell::Step::Unwrap => 1,
            });
            place = parent;
        } else if let TK::Slot(parent, _) | TK::Payload(parent, _) = &place.kind {
            fields.clear();
            place = parent;
        } else {
            return None;
        }
    }
}

/// Two projections along the same axis partition an array. A row and
/// column can intersect even when their keys differ.
fn projection(cx: &Infer<'_>, view: &TExpr) -> Option<(FnId, VarRef)> {
    let TK::Call { f, args, .. } = &view.kind else {
        return None;
    };
    if Some(f.decl) != cx.rows.role_fn(Role::ProjectRow)
        && Some(f.decl) != cx.rows.role_fn(Role::ProjectColumn)
    {
        return None;
    }
    let [TArg::Value(_, key)] = args.as_slice() else {
        return None;
    };
    let key = if let TK::Struct(parts) = &key.kind {
        let [_, col] = parts.as_slice() else {
            return None;
        };
        col
    } else {
        key
    };
    let TK::Var(k) = key.kind else { return None };
    Some((f.decl, k))
}

fn distinct_projections(cx: &Infer<'_>, a: &TExpr, b: &TExpr) -> bool {
    let Some(((f, x), (g, y))) = projection(cx, a).zip(projection(cx, b)) else {
        return false;
    };
    let keys = &cx.b.env.distinct_keys;
    f == g && x != y && (keys.contains(&(x, y)) || keys.contains(&(y, x)))
}

/// Only literal bounds and a shared cut prove separation. Calls and
/// other expressions may evaluate differently even when spelled alike.
fn apart(cx: &Infer<'_>, a: &CallArg, b: &CallArg) -> bool {
    fn range(arg: &CallArg) -> Option<next::RangeExpr> {
        let (next::Expr::Index(ix), _, 0) = super::pair::lent_index(arg)? else {
            return None;
        };
        let mut indices = ix.indices();
        let next::Expr::Range(r) = unparen(indices.next()?) else {
            return None;
        };
        indices.next().is_none().then_some(r)
    }
    fn before(cx: &Infer<'_>, a: &next::RangeExpr, b: &next::RangeExpr) -> bool {
        let Some((end, start)) = a.hi().zip(b.lo()) else {
            return false;
        };
        match (unparen(end), unparen(start)) {
            (next::Expr::Name(x), next::Expr::Name(y)) => {
                !a.is_inclusive()
                    && x.ident().zip(y.ident()).is_some_and(|(x, y)| {
                        x.text() == y.text()
                            && cx.lookup(x.text()).is_some_and(|(v, _)| cx.row(v).fixed)
                    })
            }
            (x, y) => decls::literal_int(&x)
                .zip(decls::literal_int(&y))
                .is_some_and(|(x, y)| x < y || (x == y && !a.is_inclusive())),
        }
    }
    range(a)
        .zip(range(b))
        .is_some_and(|(a, b)| before(cx, &a, &b) || before(cx, &b, &a))
}
impl Infer<'_> {
    /// Recognize the indexing call under a read of a grid getter (R04b.1.12).
    fn grid_projection<'a>(&self, view: &'a TExpr) -> Option<(Role, &'a TExpr, &'a TExpr)> {
        let TK::Elem(call) = &view.kind else {
            return None;
        };
        let TK::Call {
            recv: Some(base),
            args,
            ..
        } = &call.kind
        else {
            return None;
        };
        let (TArg::Value(_, base), [TArg::Value(_, key)]) = (base.as_ref(), args.as_slice()) else {
            return None;
        };
        let TK::Call {
            f,
            recv: Some(recv),
            ..
        } = &base.kind
        else {
            return None;
        };
        let TArg::Value(_, grid) = recv.as_ref() else {
            return None;
        };
        let cut = if Some(f.decl) == self.rows.role_fn(Role::RowViews) {
            Role::ProjectRow
        } else if Some(f.decl) == self.rows.role_fn(Role::ColumnViews) {
            Role::ProjectColumn
        } else {
            return None;
        };
        Some((cut, grid, key))
    }

    /// A write needs the original grid as its source. Cut it directly so
    /// a temporary copy of the getter cannot intercept the mutation.
    pub(super) fn writable_view(&mut self, view: TExpr) -> TExpr {
        let Some((cut, grid, key)) = self.grid_projection(&view) else {
            return view;
        };
        let Some(f) = self.rows.role_fn(cut) else {
            return view;
        };
        let mut key = key.clone();
        if cut == Role::ProjectColumn {
            let Some(Ty::Struct(_, axes, _)) = self.key_of(&grid.ty) else {
                return view;
            };
            let Some(rows) = axes.first() else {
                return view;
            };
            let all = self.full_range(rows.clone(), view.span);
            key = match self.level_key(&grid.ty, vec![all, key], view.span) {
                Ok(k) => k,
                Err(said) => return Self::error_said(view.span, said),
            };
        }
        self.index_call(f, grid.clone(), vec![Some(key)], view.span)
    }

    /// The receiver of a method that changes it, lent `mut`: never a `let` binding (R05.4.2).
    pub(super) fn mut_recv(&mut self, recv: TExpr, span: Span) -> TArg {
        let cannot = ", so it cannot be lent `mut`";
        let recv = self.writable_view(recv);
        let source = self.view_source(&recv).unwrap_or(&recv);
        if let Some(msg) = self.fixed_root(source, cpl_diag::codes::MUT_OF_IMMUTABLE, cannot) {
            self.err(span, msg);
        }
        TArg::Mut(recv)
    }
    /// How a method takes its receiver: a `mut self` (or a cache it fills) needs a place.
    pub(super) fn recv_arg(&mut self, m: FnId, recv: TExpr, span: Span) -> TArg {
        let mutable = self.items.f(m).self_mode == SelfMode::Mut;
        let cache = !self.program.cold && self.facts.writes_cache(m);
        // Check the writable place when the call opens the indexed cell.
        if (mutable || cache)
            && (self.cell_receiver(&recv) || self.is_lender(recv.projection_root()))
        {
            return TArg::Mut(recv);
        }
        let place = recv.is_receiver_place();
        if mutable {
            if !place && self.view_source(&recv).is_none() && !self.is_error(&recv.ty) {
                self.err(
                    span,
                    Msg::verdict(
                        cpl_diag::codes::MUT_OF_IMMUTABLE,
                        "a `mut self` method needs a place",
                    ),
                );
            }
            if self.b.mode.allow_region
                && self.b.mode.projected_write == Some(span)
                && self.facts.place_pair(m).is_none()
            {
                if let Err(said) = self.lent_to_write(&recv, span) {
                    return TArg::Mut(Self::error_said(span, said));
                }
                return TArg::Mut(recv);
            }
            self.mut_recv(recv, span)
        } else if cache && place {
            TArg::Mut(recv)
        } else {
            TArg::read(recv)
        }
    }

    /// A freshly cut view lends its source for the duration of a mutable call.
    /// The slice descriptor itself is temporary, so check the source's binding.
    pub(super) fn view_source<'a>(&self, view: &'a TExpr) -> Option<&'a TExpr> {
        if let Some((_, grid, _)) = self.grid_projection(view) {
            return grid.is_receiver_place().then_some(grid);
        }
        let Ty::Struct(s, ..) = self.shallow_ref(&view.ty) else {
            return None;
        };
        let TK::Call {
            f,
            recv: Some(recv),
            ..
        } = &view.kind
        else {
            return None;
        };
        let TArg::Value(_, src) = recv.as_ref() else {
            return None;
        };
        if !self.items.index_view(*s) || !self.marks.index_fns(&src.ty).contains(&f.decl) {
            return None;
        }
        if src.is_receiver_place() {
            Some(src)
        } else {
            self.view_source(src)
        }
    }

    /// A search hit on a named indexed source designates its original cell
    /// (R07.9.11). As for `a[i]`, read the key once after the RHS.
    pub(super) fn hit_path(
        &mut self,
        target: &next::Expr,
        out: &mut Vec<TStmt>,
    ) -> Option<(TExpr, Vec<super::cell::Level>)> {
        let (path, trial) = self.trial(|cx| {
            let hit = cx.expr_as_typed(target, None);
            let (source, key) = cx.hit_source(&hit)?;
            let span = hit.span;
            let key = TExpr {
                kind: TK::Field(Box::new(hit), 0),
                ty: key,
                span,
            };
            Some((source, key))
        });
        let Some((root, key)) = path else {
            self.discard(trial);
            return None;
        };
        self.commit(trial);
        let level = super::cell::Level {
            fields: Vec::new(),
            keys: vec![self.hold(key, "$idx", out)],
        };
        Some((root, vec![level]))
    }

    fn hit_source(&mut self, hit: &TExpr) -> Option<(TExpr, Ty)> {
        let TK::Unwrapped(optional) = &hit.kind else {
            return None;
        };
        // Reordered named arguments run in a prefix block. Keep it on
        // the key expression. A receiver bound there is only a temporary.
        let (pre, call) = match &optional.kind {
            TK::Block(pre, Some(call)) => (pre.as_slice(), &call.kind),
            other => (&[][..], other),
        };
        let TK::Call {
            f,
            recv: Some(recv),
            ..
        } = call
        else {
            return None;
        };
        let TArg::Value(_, src) = recv.as_ref() else {
            return None;
        };
        let (root, _) = place_path(src)?;
        if self.items.f(f.decl).lends.as_deref() != Some(&[0])
            || !src.is_receiver_place()
            || pre
                .iter()
                .any(|stmt| matches!(stmt, TStmt::Let(v, _) if v == root))
        {
            return None;
        }
        let Ty::Struct(s, args, _) = self.followed(&hit.ty) else {
            return None;
        };
        let [key, val] = args.as_slice() else {
            return None;
        };
        if Some(s) != self.role_structs.role_struct(Role::Entry)
            || self.key_of(&src.ty).as_ref() != Some(key)
            || self.cell_of(&src.ty).as_ref() != Some(val)
        {
            return None;
        }
        Some((src.clone(), key.clone()))
    }

    /// R05.8.2. Before argument reordering, the source place and the written
    /// bounds are both available. Lowering will give each slice its own local.
    pub(super) fn check_view_args(
        &mut self,
        recv: Option<&TArg>,
        args: &[CallArg],
        typed: &[Option<TArg>],
        span: Span,
    ) {
        let arguments = typed
            .iter()
            .zip(args)
            .filter_map(|(value, syntax)| Some((value.as_ref()?, Some(syntax))))
            .chain(recv.map(|value| (value, None)))
            .enumerate();
        for (i, (arg, syntax)) in arguments.clone() {
            let expr = arg.expr();
            let Some((root, path)) = self.view_source(expr).and_then(place_path) else {
                continue;
            };
            for (j, (other, written)) in arguments.clone() {
                if i == j || matches!((arg, other), (TArg::Value(_, _), TArg::Value(_, _))) {
                    continue;
                }
                let other = other.expr();
                let second = self.view_source(other);
                let Some((base, fields)) = place_path(second.unwrap_or(other)) else {
                    continue;
                };
                if root != base || !path.iter().zip(&fields).all(|(a, b)| a == b) {
                    continue;
                }
                if second.is_some()
                    && path == fields
                    && (syntax.zip(written).is_some_and(|(a, b)| apart(self, a, b))
                        || distinct_projections(self, expr, other))
                {
                    continue;
                }
                self.err(span, Msg::verdict(cpl_diag::codes::LENT_TWICE,
                    "a mutable slice overlaps another argument or their ranges cannot be proved apart"));
                return;
            }
        }
    }

    /// A view may expose its source's window, never a whole table.
    pub(super) fn view_as(&self, have: &Ty, want: &Ty) -> Option<(FnId, Ty)> {
        let Ty::Struct(h, args, _) = have else {
            return None;
        };
        if matches!(self.shallow_ref(want), Ty::Struct(s, ..) if Some(*s) == self.array_id()) {
            return None;
        }
        let f = self.marks.view(*h).filter(|_| !self.b.mode.no_view)?;
        let viewed = &self.shallow(args.first()?);
        let bounds = &self.items.f(f).bounds;
        let meets =
            (bounds.iter().filter(|(g, _)| *g == 0)).all(|(_, b)| self.has_impl(viewed, b.tr));
        let reads = !self.fit(viewed, want).is_err_and(|c| c.is_shape())
            || self.coercion(viewed, &self.shallow(want)).is_some();
        (meets && reads && self.fit(have, want).is_err_and(|c| c.is_shape()))
            .then(|| (f, viewed.clone()))
    }
    /// `e` read through the `@view` fn `f` as the `viewed` value it views, then as `want`.
    pub(super) fn read_view(&mut self, f: FnId, viewed: &Ty, e: TExpr, want: Want) -> TExpr {
        let v = self.coerce_by(f, e, viewed);
        self.coerce(v, want.ty, want.why)
    }
    /// A compared view is the value it views, read (R07.4.17): `a[1..3] == [1, 4]` compares
    /// lists, so the literal takes the source's element type.
    pub(super) fn compared_view(&mut self, e: TExpr) -> TExpr {
        match self.window_read(&e.ty) {
            Some((f, src)) => self.coerce_by(f, e, &src),
            None => e,
        }
    }

    pub(super) fn window_read(&self, ty: &Ty) -> Option<(FnId, Ty)> {
        let t = self.shallow_ref(ty);
        let Ty::Struct(_, args, _) = t else {
            return None;
        };
        self.view_as(t, args.first()?)
    }
    /// Whether `t` is written `List<T>` or `Str`: a container its holder may grow (R07.4.17).
    pub(super) fn grows(&self, t: &Ty) -> bool {
        let Ty::Struct(s, ..) = t else {
            return false;
        };
        [Role::List, Role::Str]
            .iter()
            .any(|r| self.role_structs.role_struct(*r) == Some(*s))
    }

    // A batch can also be a borrowed view. Guide literals and comprehensions
    // with the owned destination type, preserving R04.4.24 for stored cells.
    fn batch_target(&self, param: &Ty) -> Option<Ty> {
        let var @ Ty::Var(_) = self.shallow_ref(param) else {
            return None;
        };
        let tr = self.rows.role_trait(Role::BatchSource)?;
        let (_, bound, ..) = self
            .b
            .close
            .obligations
            .iter()
            .find(|(ty, b, ..)| b.tr == tr && self.shallow_ref(ty) == var)?;
        let list = self.role_structs.role_struct(Role::List)?;
        Some(Ty::Struct(
            list,
            vec![bound.args.first()?.clone()],
            Vec::new(),
        ))
    }

    pub(super) fn owned_arg(&mut self, x: &next::Expr, param: &Ty, why: super::why::Why) -> TExpr {
        let Some(target) = self.batch_target(param) else {
            return self.expr_for(x, Some(Want::new(param, why)));
        };
        let value = self.expr_for(x, Some(Want::new(&target, why)));
        if let Ty::Struct(id, ..) = self.shallow_ref(&value.ty) {
            if Some(*id) == self.role_structs.role_struct(Role::List)
                || Some(*id) == self.array_id()
            {
                return self.coerce(value, &target, why);
            }
        }
        value
    }

    pub(super) fn formal_arg(&mut self, a: &CallArg, formal: &Formal<'_>, fresh_at: usize) -> TArg {
        // In (K, xs.collect()), the first field exports K. Infer the remaining
        // fields against the local K, which is the one the trait impls see.
        let local;
        let want = if matches!(formal.why, super::why::Why::Field(..))
            && self.sticky.fresh_eq.len() > fresh_at
        {
            local = self.sticky.fresh_eq[fresh_at..]
                .iter()
                .fold(self.zonk(&formal.ty), |ty, (local, exported)| {
                    super::pattern::retag(&ty, exported, local)
                });
            &local
        } else {
            &formal.ty
        };
        if formal.mutable || formal.owned {
            self.arg(a, want, formal.mutable, formal.why)
        } else {
            self.read_arg(a, want, formal.why)
        }
    }

    /// The written argument `a` to a read-only parameter `want`: by the lending `@coerce` fn
    /// when there is one, so a list read as `[V]V` is lent, not moved (R05.3.1).
    fn read_arg(&mut self, a: &CallArg, want: &Ty, why: super::why::Why) -> TArg {
        match &a.value {
            ArgValue::Written(x) if !matches!(x, next::Expr::Mut(_)) => {
                let v = self.expr_for(x, Some(Want::new(want, why)));
                let v = self.lift_item(v, want);
                let v = self.read_at_open(v, want);
                TArg::read(self.coerce_read_why(v, want, why))
            }
            ArgValue::Written(_) | ArgValue::Checked(_) | ArgValue::Punned | ArgValue::Missing => {
                self.arg(a, want, false, why)
            }
        }
    }
}
