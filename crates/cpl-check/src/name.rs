//! A bare name in an expression: what it resolves to, and the E0201 that says it is not
//! in scope, as old words it.

use super::call::CallArg;
use super::expr::todo_trap;
use super::member::{bare_name, Called};
use super::*;
use cpl_base::ids::NodeId;
use cpl_items::decls::Role;

impl Infer<'_> {
    /// `heapq.heappush(h, 2)`: a call into a module another language has, which the habit
    /// row maps to a method of the first argument. The unknown name's error gets that call,
    /// `h.push(2)`, as its fix.
    pub(super) fn habit_call(
        &mut self,
        base: &next::Expr,
        name: Called<'_>,
        call: Option<&[CallArg]>,
        recv: &TExpr,
        span: Span,
    ) {
        let (modules, methods) = cpl_diag::habits::HEAP_METHOD_CALLS;
        let (Some(m), Some([first, rest @ ..])) = (bare_name(base), call) else {
            return;
        };
        let Some(&(_, form)) = (methods.iter()).find(|c| c.0 == name.text) else {
            return;
        };
        let (Some(h), true) = (first.written(), modules.contains(&m.as_str())) else {
            return;
        };
        let rest: Vec<String> = (rest.iter().filter_map(|a| a.written()))
            .map(|e| self.text(self.at(e)))
            .collect();
        let new = cpl_diag::habits::heap_method(form, &self.text(self.at(h)), &rest.join(", "));
        let (at, call_at) = (self.b.item.at(recv.span), self.b.item.at(span));
        let unknown =
            |m: &Msg| m.code == cpl_diag::codes::UNRESOLVED_NAME && m.at == Some(at.clone());
        if let Some(msg) = self.sink.latest_mut(unknown) {
            let title = cpl_diag::habits::HEAP_METHODS.say(&[&new]);
            msg.fixes = vec![cpl_base::msg::Fix::new(title, vec![(call_at, new)])];
        }
    }
    /// Whether bare name `n` is the `@role(todo)` fn, found in [`Infer::name`]'s order: a nearer
    /// binding or a const of that name hides it (R01.6.7).
    pub(super) fn traps(&self, n: &next::NameRef) -> bool {
        let Some(t) = n.ident() else { return false };
        let n = t.text();
        !self.hidden(n)
            && (self.fn_named(self.b.module, n))
                .is_some_and(|d| self.rows.role_fn(Role::Todo) == Some(d))
    }
    pub(super) fn bare_none(&self, e: &next::Expr) -> bool {
        matches!(super::index::unparen(e.clone()), next::Expr::Name(n) if self.names_none(&n))
    }

    /// Whether bare name `n` is the empty optional: the word `None`, unless a binding or a const
    /// of that name is nearer, in [`Infer::name`]'s order.
    pub(super) fn names_none(&self, n: &next::NameRef) -> bool {
        n.is_none() && n.ident().is_some_and(|t| !self.hidden(t.text()))
    }
    /// Whether a name `n` resolves before the module's fns: a local or parameter, the fn
    /// itself, a field of `self`, or a const.
    pub(super) fn hidden(&self, n: &str) -> bool {
        self.lookup(n).is_some()
            || self.itself(n).is_some()
            || self.self_field(n).is_some()
            || matches!(self.named(self.b.module, n), Some(decls::Named::Const(_)))
    }
    fn local_name_value(&mut self, n: &str, span: Span, id: Option<NodeId>) -> Option<TExpr> {
        if let Some(key) = self.itself(n) {
            let e = self.nested_value(key, span);
            self.read_unbound(&e, id);
            return Some(e);
        }
        let (v, ty) = self.lookup(n)?;
        self.resolve(id, Resolution::Var(self.read_fact(n, v)));
        if let Some(key) = self.generic_binding(&ty) {
            return Some(self.nested_value(key, span));
        }
        Some(TExpr {
            kind: TK::Var(v),
            ty,
            span,
        })
    }

    fn generic_binding(&self, ty: &Ty) -> Option<LambdaId> {
        let Ty::Clo(c) = ty else { return None };
        let CloRef::Lambda(id, ts, _) = &**c else {
            return None;
        };
        let (outer, _) = self.sticky.lambdas.get(id)?.generic.as_ref()?;
        (ts.len() == *outer).then_some(*id)
    }

    /// Each use gets fresh arguments beyond the enclosing parameters,
    /// including forward references and calls between siblings.
    fn nested_value(&mut self, id: LambdaId, span: Span) -> TExpr {
        let ty = match &self.sticky.lambdas[&id].generic {
            Some((outer, names)) => {
                let mut types: Vec<_> = (0..*outer).map(Ty::Param).collect();
                for _ in 0..names.len() {
                    types.push(self.new_ty(VarKind::Hole, span));
                }
                self.lambda_with_types(id, types)
            }
            None => self.lambda_ty(id),
        };
        TExpr {
            kind: TK::Itself(id),
            ty,
            span,
        }
    }
    /// Nested `fn` `n`, read above its statement in its block (R06.1.7).
    fn ahead(&mut self, n: &str, span: Span, at: Option<NodeId>) -> Option<TExpr> {
        let &(_, _, id) =
            (self.b.nest.group.iter()).find(|g| g.1.as_deref() == Some(n) && g.0 > span.start)?;
        let set = self.names_set();
        self.b.nest.ahead.push((id, n.to_string(), span, set));
        let e = self.nested_value(id, span);
        self.read_unbound(&e, at);
        Some(e)
    }
    /// A name as a value: a variant the expected enum has, a declared fn filled to the fn
    /// wanted, or what the name is bound to.
    pub(super) fn name_value(
        &mut self,
        n: &str,
        want: Option<&Ty>,
        span: Span,
        id: Option<NodeId>,
    ) -> TExpr {
        if let Some((e, i)) = self.expected_variant(n, want) {
            self.resolve(id, Resolution::Variant { enum_: e, index: i });
            return self.variant(e, i, Vec::new(), &[], span);
        }
        if let Some(e) = self.filled(n, want, span, id) {
            return e;
        }
        if let Some(e) = self.overloaded_value(n, want, span) {
            return e;
        }
        match self.defaulted_fn_value(n, (span, id), want) {
            Some(v) => v,
            None => {
                let like = want.map(|t| self.shallow(t));
                let like = if let Some(Ty::Struct(e, ..)) = like {
                    Some(e)
                } else {
                    None
                };
                self.name_in(n, span, id, like)
            }
        }
    }
    /// The name `n` read at `span`, its token `id` when the program wrote it.
    pub(super) fn name(&mut self, n: &str, span: Span, id: Option<NodeId>) -> TExpr {
        self.name_in(n, span, id, None)
    }
    /// `name`, where the value wanted is of enum `e`: a name it cannot find that is one of
    /// that enum's variants in another case says the variant's spelling (R02.7.1).
    fn name_in(&mut self, n: &str, span: Span, id: Option<NodeId>, e: Option<StructId>) -> TExpr {
        if let Some(value) = self.local_name_value(n, span, id) {
            return value;
        }
        // A field of `self`, written bare inside a method.
        if let Some(s) = self.self_expr(span) {
            if let Some(decls::Member::Field(i, ty)) = self
                .syms
                .get(n)
                .and_then(|sym| self.impls().lookup_member(&s.ty, sym))
            {
                if let Ty::Struct(struct_, ..) = self.shallow(&s.ty) {
                    self.resolve(id, Resolution::Field { struct_, index: i });
                }
                return TExpr {
                    kind: TK::Field(Box::new(s), i),
                    ty,
                    span,
                };
            }
        }
        if let Some(decls::Named::Const(c)) = self.named(self.b.module, n) {
            self.resolve(id, Resolution::Const(c));
            return self.const_read(c, span);
        }
        if let Some(d) = self.fn_named(self.b.module, n) {
            if self.rows.role_fn(Role::Todo) == Some(d) {
                let targs = Vec::new();
                self.resolve(id, Resolution::Fn { fn_: d, targs });
                let ty = self.never(None, span);
                return todo_trap(span, ty);
            }
            let f = self.fnref(d, Vec::new(), Vec::new(), span);
            let targs = f.targs.clone();
            self.resolve(id, Resolution::Fn { fn_: d, targs });
            return self.fn_item_value(f, span);
        }
        // `P` of `Mod<P>`, a value parameter, read as a value (R08.2.4).
        if let Some(p) = (self.b.env.syms.of(self.syms, n))
            .and_then(|s| self.b.generics.iter().position(|g| *g == s))
            .filter(|p| {
                self.b
                    .decl
                    .map_or(&[][..], |f| self.facts.value_params(f))
                    .contains(p)
            })
        {
            self.resolve(id, Resolution::TypeValue { param: p });
            return TExpr {
                kind: TK::TypeValue(Ty::Param(p)),
                ty: Ty::Int,
                span,
            };
        }
        if let Some(d) = self.domain_named(n, span) {
            return self.domain_read(d, span, id);
        }
        if let Some((e, i)) = self.scoped_variant(n) {
            self.resolve(id, Resolution::Variant { enum_: e, index: i });
            return self.variant(e, i, Vec::new(), &[], span);
        }
        if let Some(e) = self.ahead(n, span, id) {
            return e;
        }
        let said = if self.is_ambiguous(self.b.module, n) {
            Some(self.two_imports(n, span))
        } else if let Some(said) = self.old_optional_spelling(n, span) {
            Some(said)
        } else if let Some(a) = self.b.mode.assigning.take_if(|a| a.at == span) {
            Some(self.assigned_before_declared(n, a))
        } else if let Some(said) = self.refused_cause(n) {
            self.also_used(&said, span);
            Some(said)
        } else {
            // Every later use of a spelling that names nothing is this first one's (check.md 6.3).
            let said = self.unscoped(n, span, e);
            self.refuse_name(n, said.clone());
            Some(said)
        };
        let cause = said.unwrap_or_else(|| self.unsaid(span));
        self.no_value(span, id, cause)
    }
    /// A value the parser could not read: an error node of that.
    pub(super) fn missing_value(&mut self, span: Span, id: NodeId) -> TExpr {
        let unread = Cause::Parse(self.b.item.at(span));
        self.no_value(span, Some(id), unread)
    }
    /// A bare name that names nothing: an error node, `cause` its error.
    pub(super) fn no_value(&mut self, span: Span, id: Option<NodeId>, cause: Cause) -> TExpr {
        self.unresolved(span, id, Wanted::Value, cause)
    }
    /// `min_by(..)` where a method `min` takes its key `by:`: the help names that method.
    fn by_twin(&self, n: &str) -> Option<String> {
        let (suffix, label) = cpl_diag::habits::BY_TWIN_SUFFIX;
        let base = n.strip_suffix(suffix)?;
        let sym = self.syms.get(base)?;
        let mut fns = self.methods.methods_named(sym).to_vec();
        for tr in self.methods.traits_declaring(sym) {
            let own = self.methods.trait_fns(tr).into_iter();
            fns.extend(own.filter(|(n, _)| *n == sym).map(|(_, f)| f));
        }
        (fns.iter())
            .any(|f| self.items.f(*f).params.iter().any(|p| p.label == label))
            .then(|| cpl_diag::habits::BY_TWIN.say(&[&base]))
    }
    /// Says `n` names nothing in scope, with the fix the likeliest meaning makes.
    /// `x = v` with no `x` in scope: E0201, with `let ` as its fix where that would parse.
    fn assigned_before_declared(&mut self, n: &str, a: super::Assigning) -> Cause {
        let text = cpl_diag::msgs::check::ASSIGNED_BEFORE_DECLARED.say(&[&n]);
        let mut msg = Msg::verdict(cpl_diag::codes::UNRESOLVED_NAME, text);
        msg.help = Some(cpl_diag::msgs::check::DECLARED_AT_FIRST_VALUE.say(&[&n]));
        if a.declarable {
            msg.fixes.push(cpl_base::msg::Fix::new(
                format!("declare `{n}` with `let`"),
                vec![(
                    self.b.item.at(Span::new(a.at.start, a.at.start)),
                    "let ".into(),
                )],
            ));
        }
        let said = self.fail(a.at, msg);
        // Old's first assignment declares it, so a later use says nothing more.
        self.refuse_name(n, said.clone());
        said
    }
    fn unscoped(&mut self, n: &str, span: Span, like: Option<StructId>) -> Cause {
        if self.b.nest.mutable_lambdas.iter().any(|name| name == n) {
            let msg = &cpl_diag::msgs::check::VAR_LAMBDA_RECURSION_VAR_CANNOT_REFER_TO;
            return self.fail(span, Msg::verdict(msg.code(), msg.say(&[&n])));
        }
        let mut msg = Msg::verdict(
            cpl_diag::codes::UNRESOLVED_NAME,
            cpl_diag::msgs::check::NO_NAME_IN_SCOPE.say(&[&n]),
        );
        let own = (self.b.env.is_only.iter().rev()).find(|o| o.0 == n);
        if let Some(&(_, v, p)) = own {
            let (x, p, test) = (self.text(v), self.text(p), v.to(p));
            msg.help = Some(cpl_diag::msgs::check::IS_BINDS_ONLY_ITS_TEST.say(&[&x, &p, &p, &x]));
            msg.fixes.push(cpl_base::msg::Fix::replace(
                self.b.item.at(test),
                &format!("let {p} = {x}"),
            ));
        } else if let Some((e, v)) = like.and_then(|e| Some((e, self.variant_in_case(e, n)?))) {
            msg.help = Some(format!(
                "`{}` spells this variant `{v}`",
                self.items.s(e).name
            ));
            msg.fixes.push(cpl_base::msg::Fix::new(
                format!("change to `{v}`"),
                vec![(self.b.item.at(span), v)],
            ));
        } else if let Some(help) = self.type_as_value(n) {
            msg.text = cpl_diag::msgs::check::TYPE_NOT_A_VALUE.say(&[&n]);
            msg.help = Some(help);
        } else if let Some(fix) = self.import_fix(n, span) {
            msg.fixes.push(fix);
        } else if let Some((help, fix)) = habit(n) {
            msg.help = Some(help);
            msg.fixes.extend(fix.filter(|f| !f.is_empty()).map(|f| {
                cpl_base::msg::Fix::new(
                    format!("change to `{f}`"),
                    vec![(self.b.item.at(span), f.to_string())],
                )
            }));
        } else if let Some(help) = self.by_twin(n) {
            msg.help = Some(help);
        } else if let Some(near) = self.closest_name(n) {
            msg.help = Some(format!("did you mean `{near}`?"));
            msg.fixes.push(cpl_base::msg::Fix::new(
                format!("change to `{near}`"),
                vec![(self.b.item.at(span), near)],
            ));
        } else {
            // No std export is one character long, and contest code is full of one-letter
            // locals, so "not in the stdlib" there is only noise.
            if n.chars().nth(1).is_some() {
                msg.text = cpl_diag::msgs::check::NO_NAME_IN_SCOPE_OR_STD.say(&[&n]);
            }
            msg.help = Some(cpl_diag::msgs::check::DECLARE_IT_FIRST.say(&[&n]));
        }
        self.fail(span, msg)
    }
    /// How to make a value of `n` when it names a type in scope: a core type converts, a
    /// struct's constructor takes its parameters.
    fn type_as_value(&self, n: &str) -> Option<String> {
        let make = cpl_diag::msgs::check::MAKE_A_VALUE_WITH;
        if decls::prim_type(n).is_some() {
            return Some(make.say(&[&n, &".."]));
        }
        let sd = self.items.s(self.struct_named(self.b.module, n)?);
        let takes = match sd.ctor {
            Some(f) => !self.items.f(f).params.is_empty(),
            None => !sd.defaults.iter().all(Option::is_some),
        };
        Some(make.say(&[&n, &if takes { ".." } else { "" }]))
    }
    /// The name in scope that `n`, unknown, is most likely a slip for.
    fn closest_name(&self, n: &str) -> Option<String> {
        let in_scope = |&(_, &id): &(&String, &usize)| match self.b.decl {
            Some(_) => !self.b.env.locals[id].synthetic,
            None => !self.tops.globals[id].synthetic,
        };
        let scoped = self
            .b
            .env
            .scopes
            .iter()
            .flat_map(|s| s.iter())
            .filter(in_scope);
        let globals =
            (self.tops.global_names.iter()).filter(|&(_, &g)| !self.tops.globals[g].synthetic);
        let module = self.names.names(self.b.module);
        let names = (module.iter().map(|(name, _)| self.syms.text(*name)))
            .chain(globals.map(|(name, _)| name.as_str()))
            .chain(scoped.map(|(name, _)| name.as_str()));
        cpl_diag::closest(n, names)
    }

    /// The `use` line that brings in `n`, unknown at `span`, from the first std module that
    /// exports it as `pub`.
    fn import_fix(&self, n: &str, span: Span) -> Option<cpl_base::msg::Fix> {
        let at = *self.names.exporters(self.syms.get(n)?).first()?;
        let module = self.names.module_name(at);
        let text = self.bodies.source(&self.b.item.at(span));
        let (range, edit) = cpl_diag::use_edit(&text.text, &module, n);
        let mut target = text.at_offset(range.start)?;
        target.span.end += range.len();
        Some(cpl_base::msg::Fix::new(
            format!("add `use {module}.{n}`"),
            vec![(target, edit)],
        ))
    }
    /// `some` and `none`, the optional spellings before `Some` and `None` (decision 157): E0503
    /// with the fix `cpl migrate` applies, and its cause. `None` for any other name.
    pub(super) fn old_optional_spelling(&mut self, n: &str, span: Span) -> Option<Cause> {
        use cpl_syntax::{removed_optional_spelling, LiteralWord, OldOptional};
        let new = match removed_optional_spelling(n) {
            Some(OldOptional::Present) => self.present_name(),
            Some(OldOptional::Absent) => LiteralWord::None.text().to_string(),
            None => return None,
        };
        let text = cpl_diag::msgs::check::REMOVED_SYNTAX_IS_SPELLED_SINCE_0.say(&[&n, &new]);
        let mut msg = Msg::verdict(cpl_diag::codes::REMOVED_SYNTAX, text);
        msg.help = Some(cpl_diag::habits::OLD_OPTIONAL_SPELLING.say(&[&n]));
        msg.fixes
            .push(cpl_base::msg::Fix::replace(self.b.item.at(span), &new));
        Some(self.fail(span, msg))
    }
    /// The variant of enum `e` that the pattern path `Side.Left` (or `Left`) names, with the
    /// facts for its words: the variant, and the enum when the path writes it.
    pub(super) fn pattern_variant(
        &mut self,
        path: &[cpl_syntax::SyntaxToken],
        e: StructId,
    ) -> Option<usize> {
        let (head, owner) = path.split_last()?;
        let i = self.variant_named(e, head.text())?;
        self.resolve(Self::tok(head), Resolution::Variant { enum_: e, index: i });
        if let [owner] = owner {
            if self.struct_named(self.b.module, owner.text()) == Some(e) {
                self.resolve(Self::tok(owner), Resolution::Type(TypeRef::Struct(e)));
            }
        }
        Some(i)
    }
}

/// The help for `n`, a spelling from another language or an older CP Lang, and the one word
/// that replaces it when there is one.
fn habit(n: &str) -> Option<(String, Option<&'static str>)> {
    use cpl_diag::habits::{find, Kind};
    if let Some(fix) = cpl_syntax::removed_keyword(n) {
        return Some((format!("`{n}` was removed in CP Lang 0.2.2: {fix}"), None));
    }
    let h = find(Kind::Call, n).or_else(|| find(Kind::Value, n))?;
    Some((h.say(&[]), Some(h.fix)))
}
