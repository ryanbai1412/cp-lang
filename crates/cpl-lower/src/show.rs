//! A lowered program by its fns' names and its errors, for `cpl-dev query`.
use crate::Lowered;
use cpl_base::log::Val;
use cpl_base::show::{Names, Show, Shown};
use cpl_items::decls::{FnDecl, Owner};
use cpl_items::views::Signatures;
use cpl_ty::ty::Ty;

/// Its fns by name and its errors: `dump` shows the IR itself.
impl Show for Lowered {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        let fns: Vec<&str> = self.funcs.iter().map(|f| f.name.as_str()).collect();
        out.field("funcs", Val::Text(format!("[{}]", fns.join(", "))));
        out.count("globals", self.globals.len());
        out.seq("errors", &self.errors, names);
    }
}

/// What a trap's call stack calls a declared fn: its name after its owner's, `Box.at`.
pub(crate) fn shown_name(d: &dyn Signatures, fd: &FnDecl) -> String {
    let owner = match &fd.owner {
        Some(Owner::Struct(s)) => Some(&d.s(*s).name),
        Some(Owner::Trait(t)) => Some(&d.t(*t).name),
        Some(Owner::Impl(i)) => {
            let Ty::Struct(s, ..) = &d.imp(*i).for_ else {
                return fd.name.clone();
            };
            Some(&d.s(*s).name)
        }
        None => None,
    };
    match owner {
        Some(o) => format!("{o}.{}", fd.name),
        None => fd.name.clone(),
    }
}
