//! The checker's keyed answers (structure.md change 1b): each checks one item in a checker that
//! checks nothing else, so an answer is the same whichever body asks for it first.
use super::*;

impl Checker<'_> {
    /// The result `f`'s body fixes, checked alone by a checker that checks nothing else
    /// (structure.md change 1b, `ret`).
    pub fn finish_ret(mut self, f: FnId) -> Option<Ty> {
        let tf = self.cx.check_copy(f, 0);
        unify::ground(&tf.ret).then_some(tf.ret)
    }
    /// Fn `g`'s own body checked alone, by a checker that checks nothing else (structure.md
    /// change 1b, `body`): `None` for one with no body to check.
    pub fn finish_body(mut self, g: FnId) -> Option<BodyAnswer> {
        let cx = &mut self.cx;
        if !has_body(cx.items, g) {
            return None;
        }
        let had: HashSet<LambdaId> = cx.sticky.lambdas.keys().copied().collect();
        let before = cx.sticky.domains.clone();
        let (typed, msgs) = cx.said_in(|cx| cx.check_fn(g, Vec::new()));
        let mut a = cx.answered(typed, msgs, &had, &before);
        a.grows = cx.grows_of(g, &a.typed.body, &a.lambdas);
        a.needs_array = cx.array_reads(g);
        Some(a)
    }
    /// The context copy `ask` checked alone, by a checker that checks nothing else.
    pub fn finish_copy(mut self, ask: &CopyAsk) -> BodyAnswer {
        let cx = &mut self.cx;
        let had = cx.sticky.lambdas.keys().copied().collect();
        let before = cx.sticky.domains.clone();
        cx.copies.copy = ask.k;
        cx.sticky.checks_kept = ask.checks.unwrap_or(cx.checks);
        let (mut typed, msgs) = cx.said_in(|cx| cx.check_fn(ask.id, ask.frames.clone()));
        typed.ctx = ask.key.clone();
        cx.copies.copy = 0;
        cx.answered(typed, msgs, &had, &before)
    }
    /// Library const `c` checked alone, by a checker that checks nothing else (structure.md
    /// change 1b, `const_value`): the same answer whichever body reads it.
    pub fn finish_const(mut self, c: cpl_base::ids::ItemNo) -> Option<ConstAnswer> {
        let ((), msgs) = self.cx.said_in(|cx| cx.const_body(decls::ConstId(c)));
        let (row, typed) = self.cx.sticky.consts.get(&c).cloned()?;
        let lambdas = self.cx.sticky.lambdas.clone();
        Some(ConstAnswer {
            row,
            typed,
            lambdas,
            adds: self.cx.own_adds(),
            msgs,
        })
    }
}

/// Whether fn `g` has a body of its own that is checked: not an intrinsic lowered as its
/// operation, nor declared without one. A trait's fn is checked into its body either way.
pub fn has_body(items: &dyn Items, g: FnId) -> bool {
    let f = items.f(g);
    let of_trait = matches!(f.owner, Some(Owner::Trait(_)));
    let lowered_intrinsic = f.intrinsic.is_some() && !of_trait;
    let undeclared = matches!(f.body, decls::Body::None) && !of_trait;
    !(lowered_intrinsic || undeclared)
}

/// The answers of other bodies a check reads by key (structure.md change 1b), so its answer
/// does not depend on which bodies were checked before it.
pub trait Keyed {
    /// Where the check's events go: nowhere unless the driver logs (signals.md 4.2).
    fn log(&self) -> cpl_base::log::Log<'_> {
        cpl_base::log::Log::OFF
    }
    /// The result the body of `-> _` fn `f` fixes (R02.9.3), checked alone, with no `_` left:
    /// `None` when it fixes none, `f` declares none to fix or `f` is in a cycle of such fns,
    /// whose calls read the result as declared.
    fn ret(&self, f: FnId) -> Option<Ty>;
    /// The read-only `[K]T` parameters of fn `f`, by position, its body reads as the array
    /// itself (R07.5.11, `needs_array`), so a call fills their templates with `[K]T`: `None` for
    /// a call inside the body it asks of, whose every such parameter takes the array.
    fn needs_array(&self, f: FnId) -> Option<Vec<usize>>;
    /// Library const `c`'s answer (`const_value`): `None` for a read inside its own
    /// initializer's check, a cycle.
    fn konst(&self, c: cpl_base::ids::ItemNo) -> Option<std::sync::Arc<ConstAnswer>>;
    /// The row of the program's top-level value `t` as the whole top level's check leaves it
    /// (`global`): `None` for a check that works it out itself.
    fn global(&self, t: cpl_ty::ty::TopValueId) -> Option<Local>;
    /// Whether a body reads the top-level values it names one by one (`global`), not the whole
    /// list, so an added `let` reruns no body that does not name it (items.md I4c).
    fn by_key(&self) -> bool {
        false
    }
    /// What a body naming top-level value `t` reads of the top level's answer: the lambdas its
    /// type names (`top_value_read`), apart from `top`, so a new one reruns no other body.
    fn top_of(&self, _t: cpl_ty::ty::TopValueId) -> Option<std::sync::Arc<crate::TopRead>> {
        None
    }
    /// What a body reads of the top level's answer, whose ranges, domains and lambdas a
    /// global's type or value may name (`top_read`): `None` for a check that works the
    /// top-level values out itself (`global`).
    fn top(&self) -> Option<std::sync::Arc<crate::TopRead>>;
    /// What fn `f`'s callers decide of the `@reject`ed defaults it takes, and what its own calls
    /// decide (R06.4.17, `requires`): `None` for a check that has no answer to read.
    fn inherited(&self, f: FnId) -> Option<std::sync::Arc<Inherited>>;
    /// The error of the cycle of `_`-result fns `f` is the first fn of (R02.9.7, `ret_cycle`).
    fn ret_cycle(&self, f: FnId) -> Option<Msg>;
    /// The E0319 errors of `f`'s calls that are a growing cycle's first (R08.2.10, `expansive`).
    fn expansive(&self, f: FnId) -> Vec<Msg>;
}
