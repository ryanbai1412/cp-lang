//! Nested `fn`s: lambdas a block binds by name, made before the block is checked (R05.10).
use super::lambda::{LamBody, LamParam};
use super::*;
use cpl_base::unbuilt::Unbuilt;
use cpl_items::decls::Role;
use std::collections::{BTreeMap, BTreeSet};

impl Infer<'_> {
    /// A nested `fn`'s parameter types, each jagged one its reach (R06.4.1), and its result,
    /// reporting nothing: its types are reported once, where its lambda is made.
    fn nested_sig(&mut self, fd: &next::FnDecl) -> (Vec<Ty>, Ty) {
        self.probe(|cx| cx.fn_sig(fd, &mut Vec::new()))
    }
    pub(super) fn fn_sig(&mut self, fd: &next::FnDecl, out: &mut Vec<TStmt>) -> (Vec<Ty>, Ty) {
        let ps = nested_params(fd);
        let jag = cpl_items::jagged(&written_params(&ps));
        let mut tys = Vec::new();
        for (p, j) in ps.iter().zip(&jag) {
            tys.push(match (j, p.ty()) {
                (Some(((lo, hi), _)), _) => Ty::Range(*lo, *hi),
                (None, Some(t)) => self.body_ty(&t, out),
                (None, None) => Ty::Error(self.unsaid(p.syntax().span())),
            });
        }
        let ret = match fd.ret().and_then(|r| r.ty()) {
            Some(t) => self.body_ty(&t, out),
            None => Ty::Unit,
        };
        (tys, ret)
    }
    /// A block's runs of `fn`s: each fn is a lambda, made before the block is checked so the
    /// fns of one run can call each other (R05.10.5). A `@memo fn`'s body is one of its own,
    /// under the name only its wrapper reaches.
    pub(super) fn declare_nested(&mut self, entries: &[next::BlockEntry]) {
        let mut run: Vec<LambdaId> = Vec::new();
        let end_run = |cx: &mut Self, run: &mut Vec<LambdaId>| {
            for id in run.iter() {
                if let Some(l) = cx.sticky.lambdas.get_mut(id) {
                    l.group = run.clone();
                }
            }
            run.clear();
        };
        for e in entries {
            let next::BlockEntry::Decl(next::Decl::Fn(fd)) = e else {
                end_run(self, &mut run);
                continue;
            };
            let memo = super::stmt::is_memo(fd);
            if !memo && nested_gap(fd).is_some() {
                end_run(self, &mut run);
                continue;
            }
            let generic = fd.generics().map(|g| {
                let names: Vec<_> = g
                    .params()
                    .filter_map(|p| p.name())
                    .map(|n| self.b.env.syms.intern(self.syms, n.text()))
                    .collect();
                (self.b.generics.len(), names)
            });
            let outer = self.b.generics.len();
            if let Some((_, names)) = &generic {
                self.b.generics.extend_from_slice(names);
            }
            let (params, ret) = self.nested_sig(fd);
            self.b.generics.truncate(outer);
            let ret = match self.generator(fd) {
                Some(gen) => {
                    let sets = self.recipe_sets(gen);
                    Ty::Struct(gen, vec![ret], sets)
                }
                None => ret,
            };
            let ps = written_params(&nested_params(fd));
            let jag = cpl_items::jagged(&ps);
            let written = (ps.into_iter().zip(jag))
                .map(|((n, _), j)| (n, j.map(|(_, t)| t)))
                .collect();
            let id = self.new_lambda(LambdaInfo {
                generic,
                written,
                ..LambdaInfo::new(params, ret, self.b.decl)
            });
            let own = fd.name().map_or_else(String::new, |t| t.text().to_string());
            let at = self.at(fd).start;
            if memo {
                end_run(self, &mut run);
                self.b.nest.group.push((at, None, id));
                run.push(id);
                end_run(self, &mut run);
                continue;
            }
            self.b.nest.group.push((at, Some(own), id));
            run.push(id);
        }
        end_run(self, &mut run);
    }
    /// `fn f(x: T) -> R: body` in a block is a lambda bound to `name` (R05.10): its own name,
    /// or `None` for a `@memo fn`'s body, which only its wrapper calls.
    pub(super) fn nested_fn(
        &mut self,
        fd: &next::FnDecl,
        name: Option<&str>,
        out: &mut Vec<TStmt>,
    ) -> Option<VarRef> {
        self.nested_with_sig(fd, name, None, out)
    }
    /// A memo wrapper and the function it wraps share the same evaluated
    /// signature, including the slots containing its run-time range ends.
    pub(super) fn nested_with_sig(
        &mut self,
        fd: &next::FnDecl,
        name: Option<&str>,
        sig: Option<(Vec<Ty>, Ty)>,
        out: &mut Vec<TStmt>,
    ) -> Option<VarRef> {
        let span = self.at(fd);
        if let Some(what) = nested_gap(fd) {
            let what = what.to_string();
            let said = self.fail(span, Unbuilt::NestedFn { what });
            return Some(match name {
                Some(n) => self.bind(n, Ty::Error(said)),
                None => self.temp("$body", Ty::Error(said)),
            });
        }
        let &(_, _, id) = self.b.nest.group.iter().rev().find(|g| g.0 == span.start)?;
        let source = fd.body()?;
        let outer = self.b.generics.len();
        if let Some((_, names)) = &self.sticky.lambdas[&id].generic {
            self.b.generics.extend_from_slice(names);
        }
        let (tys, ret) = sig.unwrap_or_else(|| self.fn_sig(fd, out));
        let (body, ret) = match self.generator(fd) {
            // The walk its calls give, with the sets its siblings' and its own calls read.
            Some(gen) => {
                let walked = self.sticky.lambdas[&id].ret.clone();
                (generator_body(gen, ret, source, span), walked)
            }
            None => (LamBody::Fn(source), ret),
        };
        let params = (nested_params(fd).into_iter().zip(tys))
            .map(|(p, ty)| LamParam {
                pat: p.pattern(),
                ty: Some(ty),
                mutable: p.is_mut(),
            })
            .collect();
        self.b.nest.nested = Some(id);
        self.b.nest.recur = name.map(str::to_string);
        self.b.nest.moving = fd.is_move();
        let ret = match fd.ret().and_then(|r| r.ty()) {
            Some(t) => Want::new(&ret, Why::Written(self.at(&t))),
            None => match fd.params() {
                Some(ps) => Want::new(&ret, Why::Unwritten(self.at(&ps))),
                None => Want::bare(&ret),
            },
        };
        let mut v = self.lambda(params, Some(ret), body, None, span);
        self.b.generics.truncate(outer);
        if self.sticky.lambdas[&id].generic.is_some() {
            v.ty = self.lambda_ty(id);
        }
        self.resolve_jagged_reads(&nested_params(fd));
        self.b.nest.nested = None;
        self.b.nest.recur = None;
        // A body no name reaches (a `@memo` fn's) is the checker's own binding.
        let Some(name) = name else {
            let var = self.temp("$body", v.ty.clone());
            out.push(TStmt::Let(var, v));
            return Some(var);
        };
        let var = self.let_bind(name, false, v.ty.clone(), v, span, out);
        if let Some(t) = fd.name().filter(|t| t.text() == name) {
            self.binds(var, &t);
        }
        if fd.name().is_none_or(|t| t.text() != name) {
            if let Some(r) = self.row_mut(var) {
                r.synthetic = true;
            }
        }
        Some(var)
    }
    /// The generator-value struct a nested `-> yields T` fn's call gives (R07.6.2).
    fn generator(&self, fd: &next::FnDecl) -> Option<StructId> {
        let yields = fd.ret().is_some_and(|r| r.is_yields());
        yields.then(|| self.role_structs.role_struct(Role::Recipe))?
    }
    /// The variables bound where the code being checked is.
    pub(super) fn names_set(&self) -> BTreeSet<VarRef> {
        let top = self.top_code();
        (self.b.env.scopes.iter().enumerate())
            .flat_map(|(i, s)| {
                s.values().map(move |&l| match top && i == 0 {
                    true => VarRef::Global(l),
                    false => VarRef::Local(l),
                })
            })
            .collect()
    }

    /// A nested `fn` used above its statement, in the block `out` checked: each variable it or a
    /// sibling it may call captures must be set where it is used (E0205, R06.1.7).
    pub(super) fn captures_set(&mut self, outer: usize, out: &[TStmt]) {
        let run: Vec<LambdaId> = self.b.nest.group[outer..].iter().map(|g| g.2).collect();
        let (mine, rest) = std::mem::take(&mut self.b.nest.ahead)
            .into_iter()
            .partition(|a| run.contains(&a.0));
        self.b.nest.ahead = rest;
        let mine: Vec<(LambdaId, String, Span, BTreeSet<VarRef>)> = mine;
        if mine.is_empty() {
            return;
        }
        let mut caps: BTreeMap<LambdaId, BTreeSet<VarRef>> = BTreeMap::new();
        for s in out {
            let TStmt::Let(_, e) = s else { continue };
            let mut e = e;
            while let TK::Inject(x) | TK::Widen(x) = &e.kind {
                e = x;
            }
            let TK::Lambda { id, params, body } = &e.kind else {
                continue;
            };
            let (mut used, mut bound) = (BTreeSet::new(), BTreeSet::new());
            free_vars(body, self.top_code(), &mut used, &mut bound);
            let own = |v: &VarRef| matches!(v, VarRef::Local(l) | VarRef::Global(l) if params.contains(l));
            let free = used.difference(&bound).filter(|v| !own(v)).copied();
            caps.insert(*id, free.collect());
        }
        for (id, name, span, set) in mine {
            let group = match &self.sticky.lambdas[&id].group {
                g if g.is_empty() => vec![id],
                g => g.clone(),
            };
            let unset = (group.iter())
                .flat_map(|g| caps.get(g).into_iter().flatten())
                .find(|v| !set.contains(v));
            if let Some(v) = unset {
                let what = self.row(*v).name.clone();
                self.err(
                    span,
                    Msg::verdict(
                        cpl_diag::codes::USED_BEFORE_SET,
                        format!(
                            "`{name}` uses `{what}`, which is not set yet where `{name}` is called"
                        ),
                    ),
                );
            }
        }
    }

    /// Starts a lambda: whether it is a `move` one, and the floor to restore after it. In a `move`
    /// closure, every variable bound before it is one it owns (R05.10.15).
    pub(super) fn enter_move(&mut self) -> (bool, Option<VarRef>) {
        let moving = std::mem::take(&mut self.b.nest.moving);
        let saved = self.b.nest.move_floor;
        if moving {
            self.b.nest.move_floor = Some(match self.top_code() {
                true => VarRef::Global(self.tops.globals.len()),
                false => VarRef::Local(self.b.env.locals.len()),
            });
        }
        (moving, saved)
    }

    /// A write in a `move` closure to what it captured: it only reads what it owns (R05.10.15).
    pub(super) fn owned_capture_written(&self, place: &TExpr) -> Option<Msg> {
        let floor = self.b.nest.move_floor?;
        let mut root = place;
        while let TK::Field(b, _) | TK::Unwrapped(b) = &root.kind {
            root = b;
        }
        let TK::Var(v) = &root.kind else { return None };
        let owned = match (*v, floor) {
            (VarRef::Local(i), VarRef::Local(n)) | (VarRef::Global(i), VarRef::Global(n)) => i < n,
            (VarRef::Local(_) | VarRef::Global(_) | VarRef::Named(_), _) => false,
        };
        let name = &self.row(*v).name;
        owned.then(|| {
            let text = format!(
                "`{name}` belongs to this `move` closure, which only reads what it owns; keep \
                 changing state in a struct with a `mut` method (R05.10.15)"
            );
            Msg::verdict(cpl_diag::codes::MOVE_CAPTURE_WRITTEN, text)
        })
    }
}

fn nested_params(fd: &next::FnDecl) -> Vec<next::Param> {
    fd.params()
        .map(|l| l.params().collect())
        .unwrap_or_default()
}

impl Infer<'_> {
    /// Records each read of an earlier parameter in a jagged parameter's written range
    /// (`b: 0..a`, R06.4.1) as the variable that parameter's binder recorded: the range is read
    /// as a reach, never checked as an expression that would record it.
    fn resolve_jagged_reads(&mut self, ps: &[next::Param]) {
        let mut earlier: Vec<(String, VarRef)> = Vec::new();
        for p in ps {
            for t in p.ty().iter().flat_map(|t| t.syntax().tokens()) {
                let named = earlier.iter().find(|(n, _)| *n == t.text());
                if let (cpl_syntax::TokenKind::Ident, Some(&(_, v))) = (t.kind(), named) {
                    self.resolve(t.id(), Resolution::Var(v));
                }
            }
            let binder = p.name().and_then(|n| Some((n.text().to_string(), n.id()?)));
            let Some((name, id)) = binder else {
                continue;
            };
            let bound = (self.b.recorded.resolved.iter().rev())
                .find(|r| r.at.node == id && r.at.item == self.b.item)
                .and_then(|r| {
                    let Resolution::Binds(v) = r.to.first() else {
                        return None;
                    };
                    Some(*v)
                });
            earlier.extend(bound.map(|v| (name, v)));
        }
    }
}

/// Each parameter's name and written type, as `jagged` reads them.
fn written_params(ps: &[next::Param]) -> Vec<(String, Option<next::Type>)> {
    (ps.iter())
        .map(|p| {
            (
                p.name().map_or_else(String::new, |t| t.text().to_string()),
                p.ty(),
            )
        })
        .collect()
}

/// What a nested `fn` has that a lambda cannot carry yet. `@memo` is its wrapper's.
fn nested_gap(fd: &next::FnDecl) -> Option<&'static str> {
    use cpl_syntax::grammar::Decorator;
    let ps = nested_params(fd);
    let odd = |p: &next::Param| p.is_variadic() || p.is_named_only() || p.label().is_some();
    let memo = |x: &next::Decorator| {
        x.name().and_then(|n| Decorator::of(n.text())) == Some(Decorator::Memo)
    };
    let ret = fd.ret();
    Some(if fd.decorators().any(|x| !memo(&x)) {
        "a decorator"
    } else if fd.where_clause().is_some()
        || fd.generics().is_some_and(|g| {
            fd.is_move()
                || fd.decorators().next().is_some()
                || g.params()
                    .any(|p| p.is_const() || p.bound().is_some() || p.default().is_some())
        })
    {
        "type parameters"
    } else if ret.as_ref().is_some_and(|r| r.lends()) {
        "a `lends` result"
    } else if fd.uses().is_some() {
        "`uses`"
    } else if ps.iter().any(|p| p.is_var()) {
        "a `var` parameter"
    } else if ps
        .iter()
        .any(|p| odd(p) || p.ty().is_none() || p.default().is_some())
    {
        "a parameter a lambda cannot take"
    } else if fd.body().is_none() {
        "no body"
    } else {
        return None;
    })
}

/// A nested `-> yields T` fn's body: each call is a generator value that saves its arguments
/// and walks the body, with the enclosing fn's names, each time a `for` pulls it (R07.6.2).
fn generator_body<'b, 'a>(
    gen: StructId,
    elem: Ty,
    body: next::FnBody,
    span: Span,
) -> LamBody<'b, 'a> {
    LamBody::Built(Box::new(
        move |cx: &mut Infer<'a>, params: Vec<TExpr>, _: &Ty| {
            let takes = (params.iter())
                .filter_map(|p| {
                    if let TK::Var(v) = p.kind {
                        Some(v)
                    } else {
                        None
                    }
                })
                .collect();
            let region = cx.b.env.region.replace((false, elem.clone()));
            let ret = std::mem::take(&mut cx.b.env.ret);
            // A generator's one expression is the sequence it yields, unless it yields itself
            // (R07.2.10), as a top-level generator's is.
            let walk = match &body {
                next::FnBody::Block(b) => cx.block(b, Some(Want::UNIT)),
                next::FnBody::Expr(e) if top::yields_in(e) => {
                    cx.tail_block(&[], Some(e), Some(Want::UNIT))
                }
                next::FnBody::Expr(e) => {
                    let at = cx.at(e);
                    cx.scoped_block(at, |cx, out| {
                        cx.yield_all(e, at, out);
                        None
                    })
                }
            };
            cx.b.env.region = region;
            cx.b.env.ret = ret;
            cx.recipe_body(gen, elem, takes, vec![TStmt::Expr(walk)], span)
        },
    ))
}
