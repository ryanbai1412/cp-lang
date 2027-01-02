//! Table expressions walk each position once, in domain order (R02.8.2).
use super::*;

impl Infer<'_> {
    /// The type of one of a table's `n` axes.
    fn table_axis(&mut self, ix: &next::Type, n: usize, pre: &mut Vec<TStmt>) -> Ty {
        if let Some(ty) = decls::counted_axis(ix).or_else(|| self.array_axis(ix, pre)) {
            return ty;
        }
        let (ty, named) = self.trial(|cx| cx.body_ty(ix, pre));
        // The walk reads a lone range ending at a count again from its written ends, and
        // that read names them.
        if matches!(ty, Ty::RangeTo(..)) && n == 1 {
            self.commit_where(named, |_| false);
        } else {
            self.commit(named);
        }
        ty
    }
    /// `[D] k => e`: one cell per position of `D` in its walk order, which is the list
    /// `[e for k in D]` where a `[D]T` is wanted (R02.8.2).
    pub(crate) fn table(&mut self, t: &next::TableExpr, span: Span, want: Option<&Ty>) -> TExpr {
        let mut pre = Vec::new();
        let dims: Vec<next::GenericArg> = t.dims().map(|d| d.args().collect()).unwrap_or_default();
        let mut parts = Vec::new();
        for d in &dims {
            let next::GenericArg::Type(ix) = d else {
                return self.refuse(t, span);
            };
            parts.push(self.table_axis(ix, dims.len(), &mut pre));
        }
        // Several domains are their product, the patterns naming its parts (R04.2.11).
        let dty = match &parts[..] {
            [d] => d.clone(),
            [_, _, ..] => match self.shapes.tuple(parts.len()) {
                Some(tu) => Ty::Struct(tu, parts, Vec::new()),
                None => return self.refuse(t, span),
            },
            [] => return self.refuse(t, span),
        };
        let Some(array) = self.array_id() else {
            return self.refuse(t, span);
        };
        let sets = (0..self.shapes.n_sets(array))
            .map(|_| self.new_set())
            .collect();
        let pats = table_keys(t);
        let Some(body) = t.body() else {
            return self.refuse(t, span);
        };
        let Some((walk, room)) = self.table_walk(&dty, &dims, span, &mut pre) else {
            return self.refuse(t, span);
        };
        // The cells' type, when the table is written where an array is expected.
        let expected = |cx: &Self| {
            let Ty::Struct(a, ts, _) = cx.shallow(want?) else {
                return None;
            };
            if a != array || ts.len() != 2 {
                return None;
            }
            // In a fill such as [R, C][K]?Int = [K] _ => None, the
            // initializer builds one cell, so its body expects ?Int.
            if dty != ts[0] && !cx.converts(&dty, &ts[0]) {
                if let Ty::Struct(inner, args, _) = cx.shallow(&ts[1]) {
                    if inner == array
                        && args.len() == 2
                        && (dty == args[0] || cx.converts(&dty, &args[0]))
                    {
                        return Some(args);
                    }
                }
            }
            Some(ts)
        };
        let want_list = expected(self).and_then(|ts| {
            self.list_struct(span)
                .map(|l| Ty::Struct(l, vec![ts[1].clone()], Vec::new()))
        });
        let each = |cx: &mut Self, elem: &Ty| cx.arm_body(&body, Some(Want::new(elem, Why::Elem)));
        let list = self.fill_over(&pats, walk, room, each, want_list.as_ref(), span);
        let elem = match self.shallow_ref(&list.ty) {
            Ty::Struct(_, ts, _) if ts.len() == 1 => ts[0].clone(),
            t => Ty::Error(self.error_of(t, span)),
        };
        // Into an array over another anonymous range the cells convert as a list does, their
        // count checked, since such an array takes any `Int` (R04.3.4).
        let dty = expected(self)
            .filter(|ts| self.converts(&dty, &ts[0]))
            .map_or(dty, |ts| ts[0].clone());
        let cells = self.coerce(
            list,
            &Ty::Struct(array, vec![dty, elem], sets),
            Why::Checked,
        );
        block(pre, cells)
    }
    /// A fresh input may store wider cells than its input contract (R03.1.8).
    /// Read one integer per key, checking it in the caller where runtime bounds
    /// are in scope. Fill the destination directly, as for `[D] _ => read<R>()`.
    pub(crate) fn read_array_cells(
        &mut self,
        mut call: TExpr,
        want: Option<&Ty>,
        pre: &mut Vec<TStmt>,
    ) -> TExpr {
        let Ty::Struct(d, ts, _) = self.shallow_ref(&call.ty) else {
            return call;
        };
        let [key, cell] = ts.as_slice() else {
            return call;
        };
        let cell = self.shallow(cell);
        if !cell.is_int_range() || Some(*d) != self.array_id() {
            return call;
        }
        let wider = want.filter(|t| {
            let Ty::Struct(a, args, _) = self.shallow_ref(t) else {
                return false;
            };
            let [dest_key, dest_cell] = args.as_slice() else {
                return false;
            };
            a == d
                && self.shallow_ref(dest_cell) == &Ty::Int
                && self.zonk(dest_key) == self.zonk(key)
        });
        if wider.is_none() && !self.runtime_ranged(&cell) {
            return call;
        }
        let key = self.shallow(key);
        let target = wider.cloned().unwrap_or_else(|| call.ty.clone());
        let TK::Call {
            f,
            recv: None,
            args,
        } = &mut call.kind
        else {
            return call;
        };
        // An arbitrary @input producer may do work once for the entire array.
        if self.rows.role_fn(Role::TokenInput) != Some(f.decl)
            || f.targs.len() != 1
            || super::super::unify::made_param(self.items.f(f.decl)) != Some(0)
            || args.iter().any(|a| matches!(a, TArg::Mut(_)))
        {
            return call;
        }
        // Evaluate the arguments exactly once, even when the domain is empty.
        for arg in std::mem::take(args) {
            if let TArg::Value(_, v) = arg {
                args.push(TArg::read(self.hold(v, "$input", pre)));
            }
        }
        let span = call.span;
        f.targs[0] = Ty::Int;
        call.ty = Ty::Int;
        let count = self.domain_len(key, span);
        let room = self.hold(count, "$count", pre);
        let walk = self.ord_piece(None, Some(room.clone()), Ty::Int, span);
        let each = |cx: &mut Self, _: &Ty| cx.coerce(call, &cell, Why::Checked);
        let list = self.fill_over(&[], walk, room, each, Some(&target), span);
        self.coerce(list, &target, Why::Checked)
    }
    /// A table's walk and its initial capacity. Use the same count for both:
    /// a product or library domain may compute it with a method call.
    fn table_walk(
        &mut self,
        d: &Ty,
        dims: &[next::GenericArg],
        span: Span,
        pre: &mut Vec<TStmt>,
    ) -> Option<(TExpr, TExpr)> {
        let int = |kind| TExpr {
            kind,
            ty: Ty::Int,
            span,
        };
        let one = int(TK::Int(1));
        // An anonymous range's keys walk as integers (R04.3.4). Its
        // declaration already saved the lower bound and length.
        if let Ty::Dom(i) = d {
            let dom = &self.sticky.domains[i];
            if dom.anonymous() {
                let lo = int(TK::Var(dom.lo));
                let len = int(TK::Var(dom.len));
                let hi = int(TK::Bin(
                    BinOp::Add,
                    Box::new(lo.clone()),
                    Box::new(len.clone()),
                ));
                return Some((self.range_of(vec![lo, hi, one], Ty::Int, span), len));
            }
        }
        if let Ty::Range(lo, hi) = d {
            let ends = vec![int(TK::Int(*lo)), int(TK::Int(*hi + 1)), one];
            let walk = self.range_of(ends, Ty::Int, span);
            return Some((walk, self.domain_len(d.clone(), span)));
        }
        // A range ending at a count walks its written ends. There is
        // no saved length, so leave it to grow as it walks.
        if let Ty::RangeTo(..) = d {
            let [next::GenericArg::Type(next::Type::Range(r))] = dims else {
                return None;
            };
            let next::Expr::Range(re) = r.expr()? else {
                return None;
            };
            let walk = self.range_value(
                re.lo().as_ref(),
                re.hi().as_ref(),
                re.is_inclusive(),
                None,
                None,
                span,
            );
            return Some((walk, int(TK::Int(0))));
        }
        if !self.is_domain(d) && !self.domain_param(d) {
            return None;
        }
        let len = self.domain_len(d.clone(), span);
        let len = self.hold(len, "$count", pre);
        let walk = self.ord_piece(None, Some(len.clone()), d.clone(), span);
        Some((walk, len))
    }
    /// Whether an array over the anonymous range `from` converts to one over `to`: both are
    /// anonymous, and two written counts that differ stay a type mismatch (R04.8.10).
    fn converts(&self, from: &Ty, to: &Ty) -> bool {
        let count = |t: &Ty| {
            let t = self.shallow_ref(t);
            if let Ty::Range(lo, hi) = t {
                return Some(Some(hi - lo + 1));
            }
            let Ty::Dom(i) = t else { return None };
            let dom = &self.sticky.domains[i];
            dom.anonymous().then_some(dom.count)
        };
        let (Some(f), Some(t)) = (count(from), count(to)) else {
            return false;
        };
        f.is_none() || t.is_none() || f == t
    }
    /// `t` refused, its domain one no table walks.
    fn refuse(&mut self, t: &next::TableExpr, span: Span) -> TExpr {
        let said = self.fail(span, Unbuilt::TableOverIndex);
        self.check_refused_table(t, span);
        Self::error_said(span, said)
    }
}
