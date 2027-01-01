//! Whole-function foreign bodies and their fallback in CP-only backends.
use super::*;
use cpl_items::decls::Role;

/// C++ is opaque to the CP backends. Preserve its source and mark parameters
/// that need the list view adapter while their declared type is available.
impl Infer<'_> {
    pub(super) fn cpp_body(
        &self,
        e: &next::IntrinsicExpr,
        params: &[LocalId],
    ) -> Option<cpl_ty::intr::CppBody> {
        let list = self.role_structs.role_struct(Role::List);
        let lists = params
            .iter()
            .copied()
            .filter(|&l| matches!(&self.b.env.locals[l].ty, Ty::Struct(s, ..) if Some(*s) == list))
            .collect();
        Some(cpl_ty::intr::CppBody {
            text: e.cpp_body()?,
            lists,
        })
    }
}

pub(super) fn cpp_trap(span: Span, ty: Ty) -> TExpr {
    report::trap(
        span,
        ty,
        CheckKind::CppOnly,
        cpl_diag::msgs::interp::CPP_ONLY.say(&[]),
    )
}
