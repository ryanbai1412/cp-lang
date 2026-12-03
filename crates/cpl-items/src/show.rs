//! The declaration answers by their counts, for `cpl-dev query` (signals.md 4.4): `dump` and the
//! hover answers show the declarations themselves.
use crate::decls::{Decls, Prepared};
use crate::records::Written;
use cpl_base::show::{Names, Show, Shown};

/// How many of each declaration and error it holds: `dump` and the hover answers show them.
impl Show for Decls {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        out.count("modules", self.module_names.len());
        out.count("fns", self.fns.len());
        out.count("structs", self.structs.len());
        out.count("traits", self.traits.len());
        out.count("impls", self.impls.len());
        out.count("consts", self.consts.len());
        out.count("aliases", self.aliases.len());
        out.seq("errors", &self.errors, names);
        out.count("refused", self.refused.len());
    }
}

impl Show for Prepared {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.d.show(names, out);
        out.count("shape_count", self.shapes.len());
        out.count("row_count", self.rows.len());
    }
}

impl Show for Written {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("shape_count", self.shapes.len());
        out.count("row_count", self.rows.len());
        out.count("forms", self.forms.len());
    }
}

impl cpl_base::show::Show for crate::names::Named {
    fn show(&self, names: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        self.decl.show(names, out);
        self.at.show(names, out);
    }
}
