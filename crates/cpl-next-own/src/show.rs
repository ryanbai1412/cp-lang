//! Lend signatures and sums by their parts, for `cpl-next query`.
use crate::lend::LendSig;
use crate::Sums;
use cpl_next_base::log::Val;
use cpl_next_base::show::{Names, Show, Shown};
use cpl_next_ir::ir::Mode;
use cpl_next_ty::show::ty_text;

impl Show for LendSig {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        let params: Vec<String> = (self.params.iter().zip(&self.modes))
            .map(|(t, m)| {
                let mode = match m {
                    Mode::Read => "",
                    Mode::Mut => "mut ",
                    Mode::Own => "var ",
                };
                format!("{mode}{}", ty_text(t, names))
            })
            .collect();
        out.field("params", Val::Text(format!("[{}]", params.join(", "))));
        out.field("ret", Val::Text(ty_text(&self.ret, names)));
        if let Some(y) = &self.yields {
            out.field("yields", Val::Text(ty_text(y, names)));
        }
    }
}

/// How many bodies it sums.
impl Show for Sums {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("bodies", self.0.len());
    }
}
