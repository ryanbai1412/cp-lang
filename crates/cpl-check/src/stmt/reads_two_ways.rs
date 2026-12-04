//! A declared array filled by a fn chosen by the type it returns (R06.4.3).
use super::*;

impl Infer<'_> {
    /// E0501 for a fn chosen by the type it returns, filling a declared array whose cell type
    /// has an impl too: `let v: [D]E = gen()` reads as one draw of the array or as one draw of
    /// `E` filling every cell, so the help writes both (R06.4.3, decision 706).
    pub(super) fn reads_two_ways(
        &mut self,
        init: &next::Expr,
        written: Option<&next::Type>,
        declared: Option<&Ty>,
    ) -> bool {
        let (Some(next::Type::Array(a)), Some(array @ Ty::Struct(d, ts, _)), Some(arr)) =
            (written, declared, self.array_id())
        else {
            return false;
        };
        let (next::Expr::Call(c), true) = (crate::index::unparen(init.clone()), *d == arr) else {
            return false;
        };
        let Some((n, (tr, _))) = c.callee().and_then(|f| self.returned_by(&f)) else {
            return false;
        };
        let has = |cx: &Self, t: &Ty| {
            let r = decls::TraitRef {
                tr,
                args: Vec::new(),
            };
            let r = decls::with_defaults(cx.items, r, t);
            !cx.impls().best(t, &r).is_empty()
        };
        let (Some(cell), true) = (a.elem(), has(self, array) && has(self, &ts[1])) else {
            return false;
        };
        let whole = a.syntax().text().to_string();
        let cell = cell.syntax().text().to_string();
        let msg = format!("`{n}()` filling `{whole}` reads two ways: one draw of the array, or one draw filling every cell");
        let help = format!("write which: `{n}<{whole}>()` draws the array, `{n}<{cell}>()` one value for every cell");
        let at = self.at(init);
        self.err_help(
            at,
            Msg::verdict(cpl_diag::codes::UNSUPPORTED, msg),
            Some(help),
        );
        true
    }
}
