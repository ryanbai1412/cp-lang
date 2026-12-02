//! Check's query keys as an agent reads them (signals.md 1a).
use crate::{BodyKey, CopyAsk};
use cpl_next_base::log::Val;
use cpl_next_base::show::{Names, Show, Shown};

impl Show for BodyKey {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.fn_.show(names, out);
        if !self.frames.is_empty() {
            self.frames.show(names, out);
        }
        self.at_impl.show(names, out);
    }
}

/// The fn, which copy, and the context settings it is checked under.
impl Show for CopyAsk {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.id.show(names, out);
        out.field("copy", Val::from(self.k));
        if !self.key.is_empty() {
            self.key.show(names, out);
        }
    }
}
