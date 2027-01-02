//! Function signatures and operator declarations (R06.1.6).
use super::{ast, AttrForm, BodyForm, FnForm, ImplForm, ParamForm, Reader, TyForm};
use crate::decls::{Decls, Owner};
use crate::views::Items;
use cpl_syntax::ast::AstNode;

impl Reader<'_> {
    pub fn param(&mut self, p: &ast::Param) -> ParamForm {
        let name = self.sym(p.name());
        let label = match p.label() {
            Some(l) => self.sym(Some(l)),
            None => name,
        };
        ParamForm {
            name,
            label,
            ty: self.ty(p.ty()),
            is_self: p.is_self(),
            mutable: p.is_mut(),
            owned: p.is_var(),
            named_only: p.is_named_only(),
            variadic: p.is_variadic(),
            default: p.default(),
            span: p.syntax().span(),
            name_span: p.name().map_or(p.syntax().span(), |n| n.span()),
        }
    }

    pub fn func(&mut self, f: &ast::FnDecl, attrs: Vec<AttrForm>) -> FnForm {
        let (generics, _, mut bounds) = self.generics(f.generics());
        let mut field_bounds = Vec::new();
        self.where_bounds(f.where_clause(), &mut bounds, Some(&mut field_bounds));
        let params = (f.params().iter().flat_map(|l| l.params()))
            .map(|p| self.param(&p))
            .collect();
        let ret = f.ret();
        let lends = ret.as_ref().filter(|r| r.lends()).map(|r| {
            let srcs = r
                .lend_sources()
                .iter()
                .flat_map(|s| s.names().collect::<Vec<_>>())
                .collect::<Vec<_>>();
            (
                r.lends_mut(),
                srcs.into_iter()
                    .map(|t| (self.sym(Some(t.clone())), t.span()))
                    .collect(),
            )
        });
        let uses = (f.uses().iter().flat_map(|u| u.contexts()))
            .map(|t| self.sym(Some(t)))
            .collect();
        let graded = attrs
            .iter()
            .any(|a| a.attr == crate::attrs::Decorator::Grader);
        let body = match f.body() {
            Some(b) => BodyForm::Written(self.body_read(&attrs, b)),
            None if graded => BodyForm::Extern,
            None => BodyForm::None,
        };
        FnForm {
            name: self.sym(f.name()),
            public: f.is_pub(),
            attrs,
            generics,
            value_params: self.value_params(f.generics()),
            bounds,
            field_bounds,
            params,
            yields: ret.as_ref().is_some_and(|r| r.is_yields()),
            ret: (f.cut_ret().map(TyForm::Unread)).or_else(|| self.ty(ret?.ty())),
            lends,
            uses,
            body,
            span: f.signature_span(),
        }
    }

    /// `extern fn name(params) -> R`: a fn the judge's grader provides (R10.1.3).
    pub(super) fn extern_fn(
        &mut self,
        it: &ast::Item,
        e: &ast::ExternDecl,
        attrs: Vec<AttrForm>,
    ) -> FnForm {
        use cpl_syntax::ast::AstNode;
        let params = (e.params().iter().flat_map(|l| l.params()))
            .map(|p| self.param(&p))
            .collect();
        FnForm {
            name: self.sym(it.name()),
            public: it.is_pub(),
            attrs,
            generics: Vec::new(),
            value_params: Vec::new(),
            bounds: Vec::new(),
            field_bounds: Vec::new(),
            params,
            ret: e.ret().and_then(|r| self.ty(r.ty())),
            yields: false,
            lends: None,
            uses: Vec::new(),
            body: BodyForm::Extern,
            span: e.syntax().span(),
        }
    }
}

/// The facts a written operator needs to become a trait impl (R06.1.6).
/// Ordinary functions have no dependency on the operator table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OperatorHead {
    method: crate::sym::Sym,
    trait_name: crate::sym::Sym,
    home: crate::decls::ModId,
    takes_rhs: bool,
}

impl OperatorHead {
    pub fn lookup(d: &Decls, op: &str, binary: bool) -> Option<Self> {
        let method = d.f(d.operator_fn(op, binary)?);
        let Owner::Trait(tr) = method.owner? else {
            return None;
        };
        let td = d.t(tr);
        Some(Self {
            method: d.sym(&method.name)?,
            trait_name: d.sym(&td.name)?,
            home: td.module,
            takes_rhs: !td.defaults.is_empty(),
        })
    }
}

impl cpl_base::show::Show for OperatorHead {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("trait module", self.home.0);
    }
}

impl Reader<'_> {
    pub(in crate::decls) fn operator_impl(
        &mut self,
        head: OperatorHead,
        op: &ast::OpFnName,
        f: &FnForm,
    ) -> Option<ImplForm> {
        let mut body = f.clone();
        body.name = head.method;
        for list in op.params() {
            body.params.extend(list.params().map(|p| self.param(&p)));
        }
        let self_ty = body.params.first()?.ty.clone()?;
        let args = if !head.takes_rhs {
            Vec::new()
        } else {
            vec![body.params.get(1)?.ty.clone()?]
        };
        Some(ImplForm {
            attrs: vec![],
            generics: vec![],
            bounds: vec![],
            field_bounds: vec![],
            trait_: Some(TyForm::Named(head.trait_name, args)),
            self_ty,
            assoc: vec![],
            methods: vec![body],
            lets: vec![],
            derived: false,
            trait_home: Some(head.home),
            span: f.span,
        })
    }
}
