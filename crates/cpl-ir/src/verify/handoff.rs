//! Match each producer and consumer to the same linked item signature.
use super::*;

impl<T: StageTy + PartialEq + std::fmt::Debug> V<'_, T> {
    pub(super) fn yielded(&mut self, e: &Expr<T>) {
        self.expr(e, "a yield");
        if self.insts.is_some()
            && !matches!(&self.f.region, Some((Hands::Owned | Hands::Lent | Hands::Steered, t)) if *t == e.ty)
        {
            self.bad(
                Rule::YieldType,
                format!("yield of {:?}, expected {:?}", e.ty, self.f.region),
            );
        }
    }
    pub(super) fn region(&mut self, stmt: &Stmt<T>) {
        let Stmt::Region {
            target,
            args,
            var,
            body,
            site,
            body_site,
            lend,
            ..
        } = stmt
        else {
            unreachable!()
        };
        self.site(*site);
        self.site(*body_site);
        self.target(target);
        self.viewed(target, args);
        self.args(args, "a region's argument");
        if self.local(*var) {
            if let Target::Inst(i) = target {
                self.params(*i, args);
                self.region_item(*i, *var);
            }
        }
        self.loops += usize::from(!*lend);
        self.block(body);
        self.loops -= usize::from(!*lend);
    }
    fn region_item(&mut self, i: usize, var: usize) {
        let Some(g) = self.insts.and_then(|s| s.get(i)) else {
            return;
        };
        let got = &self.f.locals[var];
        let Some((hands, item)) = &g.region else {
            self.bad(Rule::RegionItem, format!("{} has no region", g.shown));
            return;
        };
        if got != item
            || (self.stage >= Stage::Raw
                && matches!(hands, Hands::Lent | Hands::Steered)
                && !self.f.is_lent(var))
        {
            self.bad(
                Rule::RegionItem,
                format!(
                    "{} hands {hands:?} {item:?} to local {var} of type {got:?}, lent={}",
                    g.shown,
                    self.f.is_lent(var)
                ),
            );
        }
    }
}
