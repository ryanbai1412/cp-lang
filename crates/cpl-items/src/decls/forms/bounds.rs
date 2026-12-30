//! Generic parameters and `where` bounds as written: plain ones, and field-wise ones
//! `fields(T): Tr` (R08.2.13).
use super::*;

impl Reader<'_> {
    pub fn generics(
        &mut self,
        g: Option<ast::GenericParams>,
    ) -> (Vec<Sym>, Vec<Option<TyForm>>, Vec<BoundForm>) {
        let (mut names, mut defaults, mut bounds) = (Vec::new(), Vec::new(), Vec::new());
        for p in g.iter().flat_map(|g| g.params().collect::<Vec<_>>()) {
            names.push(self.bounded(&p, &mut bounds));
            defaults.push(self.ty(p.default()));
        }
        (names, defaults, bounds)
    }

    /// The `const N: Int` parameters of `g`.
    pub(super) fn value_params(&mut self, g: Option<ast::GenericParams>) -> Vec<Sym> {
        (g.iter().flat_map(|g| g.params().collect::<Vec<_>>()))
            .filter(|p| p.is_const())
            .map(|p| self.sym(p.name()))
            .collect()
    }

    /// A generic parameter's name, its bounds pushed onto `out`.
    pub(super) fn bounded(&mut self, p: &ast::GenericParam, out: &mut Vec<BoundForm>) -> Sym {
        let name = self.sym(p.name());
        for t in p.bound().iter().flat_map(|b| b.types().collect::<Vec<_>>()) {
            out.push(BoundForm::of(name, TyForm::Written(t)));
        }
        name
    }

    /// The bounds `w` states, pushed onto `out`; a field-wise one, `fields(T): Eq` (R08.2.13),
    /// onto `fields` when the declaration takes them.
    pub fn where_bounds(
        &mut self,
        w: Option<ast::WhereClause>,
        out: &mut Vec<BoundForm>,
        mut fields: Option<&mut Vec<(Sym, BoundForm)>>,
    ) {
        for p in w.iter().flat_map(|w| w.preds().collect::<Vec<_>>()) {
            let Some(ast::Type::Path(t)) = p.ty() else {
                continue;
            };
            let trs: Vec<ast::Type> = p.bound().iter().flat_map(|b| b.types()).collect();
            if let (Some((via, of)), Some(f)) = (walked_param(&t), fields.as_deref_mut()) {
                let (via, param) = (self.syms.intern(&via), self.syms.intern(&of));
                let on = Some(ast::Type::Path(t.clone()));
                for tr in trs {
                    let (tr, on) = (TyForm::Written(tr), on.clone());
                    f.push((via, BoundForm { param, tr, on }));
                }
                continue;
            }
            let param = self.syms.intern(&crate::cycles::path_text(&t));
            for tr in trs {
                out.push(BoundForm {
                    param,
                    tr: TyForm::Written(tr),
                    on: Some(ast::Type::Path(t.clone())),
                });
            }
        }
    }
}

/// `fields` and `T` of `fields(T)`, a where bound's field-wise target (R08.2.13).
pub(in crate::decls) fn walked_param(t: &ast::PathType) -> Option<(String, String)> {
    let args: Vec<ast::Arg> = t.args()?.args().collect();
    let a = args.first().filter(|_| args.len() == 1)?;
    let of = if let Some(ast::Expr::Name(n)) = a.value() {
        n.ident()?.text().to_string()
    } else if let Some(ast::Type::Path(p)) = a.types().next() {
        crate::cycles::path_text(&p)
    } else {
        return None;
    };
    Some((crate::cycles::path_text(t), of))
}
