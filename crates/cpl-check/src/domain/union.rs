//! Disjoint domain sums (R02.9.6).
use super::*;

impl Infer<'_> {
    pub(super) fn union_size(&mut self, def: &next::Expr) -> Option<TExpr> {
        // An ordinary sum of counts can start with a domain path too.
        // Commit the path reads only when every summand is a domain.
        let inner = super::index::unparen(def.clone());
        if matches!(&inner, next::Expr::Bin(b) if b.op_kind() == Some(BinOp::Add)) {
            let (count, trial) = self.trial(|cx| cx.union_count(&inner));
            if let Some(count) = count {
                self.commit(trial);
                return Some(count);
            }
            self.discard(trial);
        }
        None
    }

    /// Disjoint sums concatenate the positions of their parts (R02.9.6).
    /// The result gets its own nominal key, starting at ordinal zero.
    fn union_count(&mut self, e: &next::Expr) -> Option<TExpr> {
        let e = crate::index::unparen(e.clone());
        if let next::Expr::Bin(b) = &e {
            if b.op_kind()? != BinOp::Add {
                return None;
            }
            let left = self.union_count(&b.lhs()?)?;
            let right = self.union_count(&b.rhs()?)?;
            return Some(self.binary(BinOp::Add, left, right, self.at(&e)));
        }
        let d = self.type_path(&e)?;
        self.resolve_domain_path(&e, &d);
        Some(self.domain_len(d, self.at(&e)))
    }
}
