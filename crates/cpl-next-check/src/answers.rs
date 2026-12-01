//! The checker's keyed answers (structure.md change 1b): each checks one item in a checker that
//! checks nothing else, so an answer is the same whichever body asks for it first.
use super::*;

impl Checker<'_> {
    /// The result `f`'s body fixes, checked alone by a checker that checks nothing else
    /// (structure.md change 1b, `ret`).
    pub fn finish_ret(mut self, f: FnId) -> Option<Ty> {
        let tf = self.cx.nested(f, 0, None);
        unify::ground(&tf.ret).then_some(tf.ret)
    }
    /// Fn `g`'s own body checked alone, by a checker that checks nothing else (structure.md
    /// change 1b, `body`): `None` for one with no body to check.
    pub fn finish_body(mut self, g: FnId) -> Option<BodyAnswer> {
        let cx = &mut self.cx;
        if !has_body(cx.items, g) {
            return None;
        }
        let n = cx.errors.len();
        let had: HashSet<LambdaId> = cx.lambdas.keys().copied().collect();
        let before = cx.domains.clone();
        let typed = cx.check_fn(g, Vec::new());
        let mut a = cx.answered(typed, n, &had, &before);
        a.grows = cx.grows_of(g, &a.typed.body, &a.lambdas);
        a.per_instance = cx.per_instance.contains(&g);
        Some(a)
    }
    /// Whether fn `f`'s body walks a type parameter's fields (R08.2.13, `per_instance`),
    /// checked alone and without asking for its calls' instances, which do not decide it.
    pub fn finish_walks(mut self, f: FnId) -> bool {
        let cx = &mut self.cx;
        cx.walks_only = true;
        cx.check_fn(f, Vec::new());
        cx.per_instance.contains(&f)
    }
    /// The context copy `ask` checked alone, by a checker that checks nothing else.
    pub fn finish_copy(mut self, ask: &CopyAsk) -> BodyAnswer {
        let cx = &mut self.cx;
        let (n, had) = (cx.errors.len(), cx.lambdas.keys().copied().collect());
        let before = cx.domains.clone();
        cx.copy = ask.k;
        let mut typed = cx.check_fn(ask.id, ask.frames.clone());
        typed.ctx = ask.key.clone();
        cx.copy = 0;
        cx.answered(typed, n, &had, &before)
    }
    /// Library const `c` checked alone, by a checker that checks nothing else (structure.md
    /// change 1b, `const_value`): the same answer whichever body reads it.
    pub fn finish_const(mut self, c: cpl_next_base::ids::ItemNo) -> Option<ConstAnswer> {
        self.cx.library_const(decls::ConstId(c), Span::default())?;
        let (row, typed) = self.cx.consts.get(&c).cloned()?;
        let lambdas = self.cx.lambdas.clone();
        Some(ConstAnswer {
            row,
            typed,
            lambdas,
            adds: self.cx.own_adds(),
        })
    }

    /// The instance of `key` at `targs` (R08.2.13) checked alone, by a checker that checks
    /// nothing else (structure.md change 1b, `instance`). `chain` is the instances link reached
    /// it through, outermost first: one of the same fn at smaller type arguments is a growth,
    /// said along the chain.
    pub fn finish_instance(
        mut self,
        key: &BodyKey,
        targs: &[Ty],
        chain: &[(FnId, Vec<Ty>)],
    ) -> InstanceAnswer {
        let cx = &mut self.cx;
        let Some(g) = key.fn_id(cx.items) else {
            return InstanceAnswer::default();
        };
        let at = cx.items.f(g).item.at(Span::default());
        let had: HashSet<LambdaId> = cx.lambdas.keys().copied().collect();
        cx.inst_stack = chain.to_vec();
        let before = cx.domains.clone();
        let mut made = Vec::new();
        let got = cx.check_instance(g, key.at_impl.clone(), targs, &at, &mut made);
        let (copy, fixed) = got.map_or((None, Vec::new()), |(c, f)| (Some(c), f));
        let mut msgs = std::mem::take(&mut cx.errors);
        msgs.append(&mut cx.growth);
        let typed = made.pop().map(|(_, _, tf)| tf);
        let lambdas = instances::made_lambdas(cx, &had);
        InstanceAnswer {
            copy,
            fixed,
            typed,
            msgs,
            lambdas,
            copies: cx.asked_copies(),
            adds: cx.own_adds(),
            domains: cx.domains.since(&before),
        }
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

/// Whether fn `f`'s body calls the `fields` role's fn (R08.2.13): only such a body can walk a
/// type parameter's fields, so only it is checked for `per_instance`. A local that shadows the
/// name still counts, which costs that check and nothing else.
pub fn walks_fields(
    items: &dyn views::Signatures,
    names: &dyn views::Names,
    rows: &dyn views::RoleRows,
    bodies: &dyn views::Bodies,
    f: FnId,
) -> bool {
    let Some(fields) = rows.role_fn(Role::Fields) else {
        return false;
    };
    let d = items.f(f);
    let body = (bodies.item(&d.item)).and_then(|it| decls::body_of(items, f, &it));
    let node = match &body {
        Some(next::FnBody::Block(b)) => b.syntax().clone(),
        Some(next::FnBody::Expr(e)) => e.syntax().clone(),
        None => return false,
    };
    node.descendants().filter_map(next::Expr::cast).any(|e| {
        let next::Expr::Call(c) = e else {
            return false;
        };
        let Some(next::Expr::Name(n)) = c.callee() else {
            return false;
        };
        let named = (n.ident()).and_then(|i| items.sym(i.text()));
        named.and_then(|s| names.fn_named(d.module, s)) == Some(fields)
    })
}
