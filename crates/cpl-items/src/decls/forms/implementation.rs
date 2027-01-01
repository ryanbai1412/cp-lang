//! Written inherent and trait implementations.
use super::{ast, AttrForm, Form, ImplForm, Reader, TyForm};
use cpl_syntax::ast::AstNode;

impl Reader<'_> {
    pub(super) fn impl_(
        &mut self,
        im: &ast::ImplDecl,
        attrs: Vec<AttrForm>,
        more: &mut Vec<Form>,
    ) -> Option<(ImplForm, Vec<ast::Decorator>)> {
        let (mut generics, _, mut bounds) = self.generics(im.generics());
        // `impl Show for Bitset<D: Show>`: a parameter the head writes with its bounds (decision 460).
        if let Some(ast::Type::Path(p)) = im.self_ty() {
            for a in p
                .generic_args()
                .iter()
                .flat_map(|g| g.args().collect::<Vec<_>>())
            {
                if let ast::GenericArg::Param(q) = a {
                    let n = self.bounded(&q, &mut bounds);
                    if !generics.contains(&n) {
                        generics.push(n);
                    }
                }
            }
        }
        let mut field_bounds = Vec::new();
        self.where_bounds(im.where_clause(), &mut bounds, Some(&mut field_bounds));
        let mut traits = self.bound_types(im.trait_ref()).into_iter();
        let members = im.members();
        let assoc = (members
            .iter()
            .flat_map(|m| m.assoc_types().collect::<Vec<_>>()))
        .filter_map(|a| {
            Some((
                self.sym(a.name()),
                a.syntax().span(),
                TyForm::Written(a.ty()?),
            ))
        })
        .collect();
        let mut unknown = Vec::new();
        let methods = (members.iter().flat_map(|m| m.fns().collect::<Vec<_>>()))
            .map(|f| {
                let (attrs, other) = self.attrs(f.decorators());
                unknown.extend(other);
                self.func(&f, attrs)
            })
            .collect();
        let form = ImplForm {
            attrs,
            generics,
            bounds,
            field_bounds,
            trait_: traits.next(),
            self_ty: TyForm::Written(im.self_ty()?),
            assoc,
            methods,
            lets: self.lets(&members),
            derived: false,
            trait_home: None,
            span: im.syntax().span(),
        };
        // R08.1.2: each trait gets its own implementation and default methods.
        // Keep the shared syntax and item identity, as for derived forms.
        more.extend(traits.map(|tr| {
            Form::Impl(ImplForm {
                trait_: Some(tr),
                ..form.clone()
            })
        }));
        Some((form, unknown))
    }
}
