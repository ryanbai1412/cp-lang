//! Building keys shared by indexed reads and writes (R01.8.5).
use super::call::CallArg;
use super::*;

impl Infer<'_> {
    /// Split a product key only when its cell is itself an array and
    /// the brackets supply additional indices (R01.8.5).
    pub(super) fn table_prefix(&self, ty: &Ty, supplied: usize) -> Option<(usize, Ty)> {
        let Ty::Struct(array, args, _) = self.shallow_ref(ty) else {
            return None;
        };
        if Some(*array) != self.array_id() {
            return None;
        }
        let [domain, cell] = args.as_slice() else {
            return None;
        };
        let Ty::Struct(tuple, axes, _) = self.shallow_ref(domain) else {
            return None;
        };
        (self.is_tuple(*tuple)
            && axes.len() < supplied
            && !axes.is_empty()
            && matches!(self.shallow_ref(cell), Ty::Struct(inner, ..) if inner == array))
        .then(|| (axes.len(), cell.clone()))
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
        let want = if let Some(Ty::Struct(_, fields, _)) = self.ranged_key(s, parts) {
            fields
        } else {
            Vec::new()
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
}
