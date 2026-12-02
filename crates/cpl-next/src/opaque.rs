//! `Debug` for query answers too large to print whole: `cpl-next query` shows them by name
//! until their query shows them by parts (`Query::show_value`).
use crate::front::{StdForms, StdModule};
use crate::linked::Built;
use std::fmt;

impl fmt::Debug for StdModule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StdModule")
    }
}

impl fmt::Debug for StdForms {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StdForms")
    }
}

/// Whether it built, and how many diagnostics stopped it: the program is shown by `dump`.
impl fmt::Debug for Built {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Ok(_) => f.write_str("Built"),
            Err(ds) => write!(f, "Stopped({} diagnostics)", ds.len()),
        }
    }
}
