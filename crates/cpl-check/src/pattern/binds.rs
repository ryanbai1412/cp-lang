//! What checking a pattern gives besides its test.

use super::*;

/// What a pattern gives besides its test: a `let` per name it binds, read once the test holds,
/// and the cause of its first error, which leaves what the arms cover uncounted (check.md 4.3).
#[derive(Default)]
pub(crate) struct Binds {
    pub(crate) lets: Vec<TStmt>,
    pub(crate) flaw: Option<Cause>,
}
impl Binds {
    pub(crate) fn flawed(&mut self, c: Cause) {
        self.flaw.get_or_insert(c);
    }
    pub(crate) fn flaw_in(&mut self, c: Option<Cause>) {
        if let Some(c) = c {
            self.flawed(c);
        }
    }
}
