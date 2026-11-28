//! E0904: what an array the input fills costs against the judge's memory limit.

use super::*;

impl Cx<'_> {
    /// E0904: an array the input alone can fill past the judge's memory limit (R03.1.9). Only
    /// one-domain arrays of fixed-width cells are measured; nothing else is claimed.
    pub(super) fn memory_peak(&mut self, name: &str, t: &Ty, span: Span) {
        let (Some(judge), Some(arr)) = (&self.judge, self.array_id()) else {
            return;
        };
        let Ty::Struct(a, ts, _) = self.shallow(t) else {
            return;
        };
        let (Some(key), Some(elem)) = (ts.first().map(|d| self.shallow(d)), ts.get(1)) else {
            return;
        };
        let (lo, hi) = match key {
            Ty::Dom(i) => self.domains[i].within,
            Ty::Range(lo, hi) => (Some(lo), Some(hi)),
            _ => return,
        };
        let width: u128 = match self.shallow(elem) {
            Ty::I128 => 16,
            Ty::Int | Ty::U64 | Ty::Dom(_) => 8,
            Ty::Bool | Ty::Char => 1,
            _ => return,
        };
        let (Some(lo), Some(hi)) = (lo, hi) else {
            return;
        };
        let cells = u128::try_from(hi - lo + 1).unwrap_or(0);
        let (bytes, limit) = (cells * width, u128::from(judge.memory_mb) << 20);
        if a == arr && bytes > limit {
            let (mb, judge) = (judge.memory_mb, judge.name.clone());
            let size = cpl_diag::human_bytes(bytes);
            self.err(
                span,
                Msg::verdict(
                    cpl_diag::codes::MEMORY_OVER_PROFILE,
                    cpl_diag::msgs::check::MEMORY_OVER_PROFILE.say(&[
                        &size,
                        &mb,
                        &judge,
                        &format!("`{name}` {size}"),
                    ]),
                ),
            );
        }
    }
}
