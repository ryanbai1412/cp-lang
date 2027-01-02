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

/// A fn the judge's grader provides (R10.1.3): in C++ the call of the grader's own fn by its
/// name, and in a CP backend the trap that says only the C++ build runs it.
pub(super) fn extern_body(
    f: &cpl_items::decls::FnDecl,
    ret: &Ty,
    cpp: &mut Option<cpl_ty::intr::CppBody>,
) -> TExpr {
    let args: Vec<&str> = f.params.iter().map(|p| p.name.as_str()).collect();
    let call = format!("::{}({});", f.name, args.join(", "));
    let text = if *ret == Ty::Unit {
        call
    } else {
        format!("return {call}")
    };
    *cpp = Some(cpl_ty::intr::CppBody {
        text,
        lists: Vec::new(),
    });
    cpp_trap(Span::new(0, 0), ret.clone())
}
