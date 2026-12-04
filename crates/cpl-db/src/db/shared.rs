//! [`Shared`]: a value answers share instead of copying.

use cpl_base::show::{Names, Show, Shown};
use std::sync::Arc;

/// A value the snapshot shares, compared by what it holds, so an equal recompute leaves its
/// readers' answers (early cutoff). A float that is not equal to itself only reruns readers.
pub struct Shared<T>(pub Arc<T>);

impl<T: Show> Show for Shared<T> {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.0.show(names, out);
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Shared<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Shared(self.0.clone())
    }
}

impl<T: PartialEq> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || *self.0 == *other.0
    }
}

impl<T: PartialEq> Eq for Shared<T> {}
