//! The driver's `check::Cx`: what a check reads, wired to the declarations and queries.

use cpl_next_check as check;
use cpl_next_decls::decls;

/// What a check reads, answered by the driver: the declarations, the loaded bodies and the
/// queries a keyed check asks.
pub(crate) struct CheckCx<'a> {
    pub d: &'a decls::Decls,
    pub bodies: &'a dyn cpl_next_decls::views::Bodies,
    pub consts: &'a dyn check::Consts,
    pub keyed: &'a dyn check::Keyed,
}

impl<'a> check::Cx<'a> for CheckCx<'a> {
    fn views(&self) -> check::Views<'a> {
        check::Views {
            items: self.d,
            names: self.d,
            item_errors: self.d,
            facts: self.d,
            rows: self.d,
            marks: self.d,
            role_structs: self.d,
            shapes: self.d,
            methods: self.d,
            doms: self.d,
            tables: self.d,
            top: self.d,
            syms: &self.d.syms,
            program: self.d.program,
        }
    }
    fn bodies(&self) -> &'a dyn cpl_next_decls::views::Bodies {
        self.bodies
    }
    fn consts(&self) -> &'a dyn check::Consts {
        self.consts
    }
    fn keyed(&self) -> &'a dyn check::Keyed {
        self.keyed
    }
}
