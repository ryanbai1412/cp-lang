//! A lowered program by its fns' names and its errors, for `cpl-next query`.
use crate::Lowered;
use cpl_next_base::log::Val;
use cpl_next_base::show::{Names, Show, Shown};

/// Its fns by name and its errors: `dump` shows the IR itself.
impl Show for Lowered {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        let fns: Vec<&str> = self.funcs.iter().map(|f| f.name.as_str()).collect();
        out.field("funcs", Val::Text(format!("[{}]", fns.join(", "))));
        out.count("globals", self.globals.len());
        out.seq("errors", &self.errors, names);
    }
}
