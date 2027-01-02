//! A member the receiver's type does not have: what the name likely meant (R08.1.4), and an
//! `in` its type does not have: the scan it likely meant (R12.4.7), and an operator its impls
//! take another right side for (R08.1.5), and a label another language gives the argument
//! (R06.1.6), and a default or a range given as arguments (R06.1.5).
use super::call::CallArg;
use super::formal::Formal;
use super::member::Called;
use super::*;

impl<'a> Infer<'a> {
    /// `x.m` where `x`'s type has no member `m`: the error, with the fix the name points to.
    pub(super) fn no_member(
        &mut self,
        base: Span,
        rt: &Ty,
        name: Called,
        call: Option<&[CallArg]>,
        span: Span,
    ) -> TExpr {
        let wanted = Wanted::Member(Box::new(MemberHole {
            recv: rt.clone(),
            base: resolved::MemberBase::Value,
            want: None,
            offered: Vec::new(),
        }));
        self.resolve_member(name, Resolution::Error { wanted });
        if let Some((was, help)) = self.renamed(rt, base, name, call) {
            let (code, text) = match was {
                Some(now) => (
                    cpl_diag::codes::REMOVED_SYNTAX,
                    cpl_diag::msgs::check::REMOVED_SYNTAX_IS_GONE_IN_0.say(&[&name.text, &now]),
                ),
                None => (
                    cpl_diag::codes::UNKNOWN_FIELD,
                    format!("`{}` has no member `{}`", self.show(rt), name.text),
                ),
            };
            let said = self.fail_help(span, Msg::verdict(code, text), Some(help));
            return Self::error_said(span, said);
        }
        if let Some(cause) = self.error_cause(rt) {
            return Self::error_said(span, cause);
        }
        if let Ty::Var(x) = self.shallow_ref(rt) {
            return self.open_receiver(*x, base, name.text, span);
        }
        // A fn value implements no trait (R05.10.16): `f.clone()` names a trait method it lacks.
        let traits = name.sym.map(|n| self.methods.traits_declaring(n));
        if matches!(self.shallow_ref(rt), Ty::Clo(_) | Ty::Fn(..))
            && traits.is_some_and(|t| !t.is_empty())
        {
            let text = format!(
                "fn values implement no trait, so they have no `{}`: one with no heap captures \
                 copies as it is; make an owning one again where a second is needed (R05.10.16)",
                name.text
            );
            let mut msg = Msg::verdict(cpl_diag::codes::MISSING_IMPL, text);
            if let Some(fix) = self.op_first(name, base, call, span) {
                msg.fixes.push(fix);
            }
            let said = self.fail(span, msg);
            return Self::error_said(span, said);
        }
        let (help, fix) = (self.empty_by_len(rt, name))
            .or_else(|| self.called_on_arg(rt, base, name, call, span))
            .or_else(|| self.index_of_call(rt, base, name, call, span))
            .or_else(|| self.float_text(rt, base, name, call, span))
            .or_else(|| self.map_insert(rt, base, name, call, span))
            .or_else(|| self.str_test(rt, base, name, call, span))
            .or_else(|| self.iterator_index(rt, base, name, call, span))
            .or_else(|| self.excluded_fold(rt, name, call, span))
            .or_else(|| self.partition_point(base, name, call, span))
            .unzip();
        let help = help
            .or_else(|| self.collection_help(rt, base, name, call))
            .or_else(|| self.free_fn_help(base, name, call))
            .or_else(|| self.range_domain_help(rt, base, name))
            .or_else(|| self.lacked_trait_help(rt, name))
            .or_else(|| self.tuple_parts(rt));
        let help = help.or_else(|| self.members_listed(rt, name.text));
        let text = format!("`{}` has no member `{}`", self.show(rt), name.text);
        let mut msg = Msg::verdict(cpl_diag::codes::UNKNOWN_FIELD, text);
        msg.fixes
            .extend(fix.or_else(|| self.domain_member_fix(rt, name, call, false)));
        let said = self.fail_help(span, msg, help);
        Self::error_said(span, said)
    }
    /// Lookups on the same open variable share one failure until another
    /// constraint fixes its type.
    fn open_receiver(&mut self, x: usize, base: Span, member: &str, span: Span) -> TExpr {
        let text = format!("cannot infer the type needed to look up `{member}`");
        let msg = Msg::verdict(cpl_diag::codes::INFERENCE_NEEDS_ANNOTATION, text);
        let recv = self.text(base);
        let help = if self.lookup(&recv).is_some() {
            format!("write the type of `{recv}` where it is declared")
        } else {
            "give the value before the dot an explicit type".to_string()
        };
        let cause = self.fail_help(base, msg, Some(help));
        self.fail_var(x, cause.clone());
        Self::error_said(span, cause)
    }
    fn collection_help(
        &self,
        rt: &Ty,
        base: Span,
        name: Called,
        call: Option<&[CallArg]>,
    ) -> Option<String> {
        let Ty::Struct(id, args, _) = self.shallow_ref(rt) else {
            return None;
        };
        if Some(*id) == self.role_structs.role_struct(Role::List) && call?.is_empty() {
            let range =
                matches!(args.first(), Some(Ty::Struct(s, ..)) if Some(*s) == self.range_struct());
            return cpl_diag::habits::shuffle_help(name.text, &self.text(base), range);
        }
        self.ordered_help(rt, name)
    }

    pub(super) fn ordered_help(&self, rt: &Ty, name: Called) -> Option<String> {
        let Ty::Struct(id, ..) = self.shallow_ref(rt) else {
            return None;
        };
        let decl = self.items.s(*id);
        cpl_diag::habits::ordered_help(&self.names.module_name(decl.module), &decl.name, name.text)
    }

    /// A range can cover just part of its key domain. A type member belongs
    /// to the whole domain, so explain both choices without rewriting the range.
    fn range_domain_help(&self, rt: &Ty, base: Span, name: Called<'_>) -> Option<String> {
        let Ty::Struct(id, args, _) = self.shallow_ref(rt) else {
            return None;
        };
        if Some(*id) != self.range_struct() {
            return None;
        }
        let key = args.first()?;
        self.member_type(key, name.text)?;
        let member = name.text;
        let shown = self.show(key);
        if self
            .domain_ty(&shown)
            .is_some_and(|(t, errors)| t == *key && errors.is_empty())
        {
            return Some(format!("for the whole domain, write `{shown}.{member}`"));
        }
        let range = self.text(base);
        Some(format!(
            "name the positions with `domain D = {range}`, then write `D.{member}`"
        ))
    }

    /// `x.f(a)` where `f` is a fn without `self` in scope: the call it means is `f(x, a)`
    /// (R06.1.2).
    pub(super) fn free_fn_help(
        &self,
        base: Span,
        name: Called<'_>,
        call: Option<&[CallArg]>,
    ) -> Option<String> {
        let args = call?;
        let Some(decls::Named::Fn(f)) = self.named(self.b.module, name.text) else {
            return None;
        };
        if self.items.f(f).self_ty.is_some() {
            return None;
        }
        let mut written = vec![self.text(base).to_string()];
        written.extend(args.iter().map(|a| self.text(a.at).to_string()));
        let m = &name.text;
        Some(format!(
            "`{m}` is a free fn, not a method: `{m}({})`",
            written.join(", ")
        ))
    }
    /// `x.m(..)` where a fn the receiver has declares `@aka(m)` or `@was(m)`: the call it means.
    /// The name `@was` gives back is said in an E0503 (R06.4.11).
    fn renamed(
        &self,
        rt: &Ty,
        base: Span,
        name: Called<'_>,
        call: Option<&[CallArg]>,
    ) -> Option<(Option<String>, String)> {
        let m = &name.text;
        let f = (self.methods.renamed_from(m).into_iter()).find_map(|id| {
            let f = self.items.f(id);
            (f.aka.iter().chain(&f.was).any(|n| n == m)).then_some(())?;
            let generic = matches!(f.self_ty, Some(Ty::Param(_)));
            (self.member_named(rt, self.syms.get(&f.name)).is_some()
                || (!generic && self.self_fits(id, rt)))
            .then_some(f)
        })?;
        let now = &f.name;
        let written = self.called_as(&self.text(Span::new(base.start, name.span.start)), f, call);
        match f.was.iter().any(|w| w == m) {
            true => Some((Some(now.clone()), format!("write `{written}`"))),
            false => Some((None, format!("`{m}` is spelled `{now}`: `{written}`"))),
        }
    }
    /// The call as written with the member's name replaced by `f`'s: `x.m(a)` reads `x.now(a)`,
    /// `x.m()` of a getter reads `x.now`, and `x.m` of a fn not one reads `x.now()`.
    fn called_as(&self, prefix: &str, f: &decls::FnDecl, call: Option<&[CallArg]>) -> String {
        let mut written = prefix.to_owned() + &f.name;
        if let Some(args) = Some(call.unwrap_or(&[])).filter(|a| !(f.getter && a.is_empty())) {
            let args: Vec<String> = args.iter().map(|a| self.text(a.at)).collect();
            written = format!("{written}({})", args.join(", "));
        }
        written
    }
    /// `x.m(a)` where `x`'s own `m` does not take this many arguments and a fn the receiver has
    /// declares `@aka(m, args: n)` for this count: E0303 naming that fn, with the call it means
    /// (R12.13.4).
    pub(super) fn aka_args(
        &mut self,
        own: &FnRef,
        recv: &TArg,
        call: Option<&[CallArg]>,
        span: Span,
    ) -> Option<Cause> {
        let args = call?;
        let x = recv.expr();
        let (n, mine) = (args.len(), self.items.f(own.decl));
        let need = mine.params.iter().filter(|p| p.default.is_none()).count();
        if (need..=mine.params.len()).contains(&n) {
            return None;
        }
        let (m, rt) = (&mine.name, self.recv_ty(&x.ty));
        let f = (self.methods.renamed_from(m).into_iter()).find_map(|id| {
            let f = self.items.f(id);
            (f.aka_args.iter()).find(|(a, k)| a == m && *k == n)?;
            let generic = matches!(f.self_ty, Some(Ty::Param(_)));
            (self.member_named(&rt, self.syms.get(&f.name)).is_some()
                || (!generic && self.self_fits(id, &rt)))
            .then_some(f)
        })?;
        let help = format!(
            "`{m}` with {n} argument{} is spelled `{}`: `{}`",
            if n == 1 { "" } else { "s" },
            f.name,
            self.called_as(&format!("{}.", self.text(x.span)), f, call)
        );
        let k = mine.params.len();
        let text = format!(
            "`{m}` takes {k} argument{}, not {n}",
            if k == 1 { "" } else { "s" }
        );
        Some(self.fail_help(
            span,
            Msg::verdict(cpl_diag::codes::WRONG_ARG_COUNT, text),
            Some(help),
        ))
    }
    /// `list(map(int, input().split()))`: an unknown name, just reported at `callee`, called on
    /// a read of the input. Python's line read gets the help that input is read by token here,
    /// and no guess at the name.
    pub(super) fn line_read(&mut self, callee: Span, args: &[CallArg]) {
        let at = self.b.item.at(callee);
        let unknown = |m: &Msg| m.code == cpl_diag::codes::UNRESOLVED_NAME && m.at == Some(at);
        let reads = args.iter().any(|a| {
            let super::call::ArgValue::Written(e) = &a.value else {
                return false;
            };
            e.syntax()
                .descendants()
                .filter_map(next::Expr::cast)
                .any(|e| reads_input(&e))
        });
        let Some(msg) = self.sink.last_mut().filter(|m| reads && unknown(m)) else {
            return;
        };
        msg.help = Some(cpl_diag::habits::MEMBER_FOR_CALL_2.say(&[]));
        msg.fixes.clear();
    }
    /// A comparison with an operand that is the error, which is the error. C++'s
    /// `st.find(x) != st.end()`, whose `end` was just reported missing, gives that error the
    /// help and fix `x in st`.
    pub(super) fn keyed_find(
        &mut self,
        op: CmpOp,
        (l, r): (&next::Expr, &next::Expr),
        links: usize,
        tys: [&Ty; 2],
        span: Span,
    ) -> TExpr {
        let bad = (tys.into_iter()).find(|t| self.is_error(t));
        let cause = self.error_of(bad.unwrap_or(tys[0]), span);
        if links == 1 {
            self.keyed_find_help(op, l, r);
        }
        Self::error_said(span, cause)
    }
    fn keyed_find_help(&mut self, op: CmpOp, l: &next::Expr, r: &next::Expr) -> Option<()> {
        let (finds, ends) = cpl_diag::habits::KEYED_FIND_CALLS;
        let ((m, f, xs), (at, e, none)) = (member_call(l)?, member_call(r)?);
        let [x] = xs.as_slice() else {
            return None;
        };
        let named = finds.contains(&f.as_str()) && ends.contains(&e.as_str());
        let missing = (self.sink.last()).is_some_and(|m| m.code == cpl_diag::codes::UNKNOWN_FIELD);
        let tested = matches!(op, CmpOp::Ne | CmpOp::Eq);
        if !(named && missing && tested && m == at && none.is_empty()) {
            return None;
        }
        let x = self.text(self.at(&x.value()?));
        let new = cpl_diag::habits::keyed_find(&x, &m, matches!(op, CmpOp::Eq));
        let (l, r) = (self.at(l), self.at(r));
        let edits = vec![(self.b.item.at(Span::new(l.start, r.end)), new.clone())];
        let msg = self.sink.last_mut()?;
        msg.help = Some(cpl_diag::habits::KEYED_FIND.say(&[&new]));
        msg.fixes.push(cpl_base::msg::Fix::write(&new, None, edits));
        Some(())
    }
    /// `m.count(k)` whose argument does not fit, on a receiver `in` tests: C++ counts a key's
    /// copies, which is `k in m` here. Gives the mismatch first in `said` that help and fix.
    pub(super) fn keyed_count(
        &mut self,
        decl: FnId,
        recv: Option<(Span, Ty)>,
        call: Option<&[CallArg]>,
        span: Span,
        said: &mut [Msg],
    ) {
        let (Some([arg]), Some((at, ty))) = (call, recv) else {
            return;
        };
        let named = cpl_diag::habits::KEYED_COUNT_CALL.contains(&self.items.f(decl).name.as_str());
        let mismatch = (said.first()).is_some_and(|m| m.code == cpl_diag::codes::TYPE_MISMATCH);
        if !(named && mismatch && arg.label.is_none()) {
            return;
        }
        let rt = self.recv_ty(&ty);
        let traits =
            (self.syms.get("in")).map_or_else(Vec::new, |op| self.rows.operator_traits(op));
        if !traits.into_iter().any(|tr| self.has_impl(&rt, tr)) {
            return;
        }
        let new = cpl_diag::habits::keyed_count(&self.text(arg.at), &self.text(at));
        let fix = cpl_base::msg::Fix::replace(self.b.item.at(span), &new);
        let msg = &mut said[0];
        msg.help = Some(cpl_diag::habits::KEYED_COUNT.say(&[&new]));
        msg.fixes.push(fix);
    }
    /// `a op b` on a struct, as its operator trait's fn, unless `a`'s one impl of the trait takes
    /// another right side: then E0606 with the expected operand or a local impl to add,
    /// or E0302 with the call `b` lacks.
    pub(super) fn struct_operator(
        &mut self,
        found: (TraitId, String, FnId),
        l: TExpr,
        r: TExpr,
        op: BinOp,
        span: Span,
    ) -> TExpr {
        // Resolved as far as unification has gone: impl lookup reads only what a type is now.
        let (lt, rt) = (self.zonk(&l.ty), self.zonk(&r.ty));
        let text = |t: &Ty| matches!(t, Ty::Struct(s, ..) if self.role_structs.role_struct(Role::Str) == Some(*s));
        let open = self.unknown(&rt) || self.mentions_error(&rt);
        let takes = decls::TraitRef {
            tr: found.0,
            args: vec![rt.clone()],
        };
        if text(&lt) && !open && !self.impls().holds(&lt, &takes) {
            let help = cpl_diag::habits::BAD_OPERANDS_2.say(&[]);
            return self.cant_combine(op, &lt, &rt, span, Some(help));
        }
        let open = self.unknown(&rt) || self.mentions_error(&rt) || self.unknown(&lt);
        if open {
            return self.operator_call(found, l, Some(r), span);
        }
        let wanted = self.op_rhs(op, &lt).map(|w| self.zonk(&w));
        let Some(want) = wanted.filter(|w| *w != rt && !self.impls().holds(&lt, &takes)) else {
            return self.operator_call(found, l, Some(r), span);
        };
        if self.reads_by_coerce(&rt) {
            let r = self.read(r);
            return self.operator_call(found, l, Some(r), span);
        }
        let (tn, ls, rs) = (
            self.items.t(found.0).name.clone(),
            self.show(&lt),
            self.show(&rt),
        );
        let sig = if let Ty::Clo(c) = &rt {
            Some(self.clo_sig(c))
        } else if let Ty::Fn(ps, ret, _) = &rt {
            Some((ps.clone(), (**ret).clone()))
        } else {
            None
        };
        let uncalled = sig.is_some_and(|(ps, ret)| ps.is_empty() && self.zonk(&ret) == want);
        let (code, text, help) = if uncalled {
            let text =
                cpl_diag::msgs::check::TYPE_MISMATCH_EXPECTED_FOUND.say(&[&self.show(&want), &rs]);
            let help = cpl_diag::habits::NO_OPERATOR_IMPL_2.say(&[&self.text(r.span)]);
            (cpl_diag::codes::TYPE_MISMATCH, text, help)
        } else {
            let text = cpl_diag::msgs::check::MISSING_IMPL_DOES_NOT_IMPLEMENT
                .say(&[&ls, &format!("{tn}<{rs}>")]);
            let help = if takes.can_impl_in(self.items, self.b.module, &lt) {
                cpl_diag::habits::NO_OPERATOR_IMPL_3.say(&[&tn, &rs, &ls, &ls, &op, &rs])
            } else {
                format!(
                    "with `{ls}` on the left, `{op}` expects `{}` on the right",
                    self.show(&want)
                )
            };
            (cpl_diag::codes::MISSING_IMPL, text, help)
        };
        let said = self.fail_help(span, Msg::verdict(code, text), Some(help));
        Self::error_said(span, said)
    }
    /// The call's arguments bound to `fd`'s `formals`, as `args` does. When the count is wrong,
    /// one argument too many to a fn whose result is optional, `m.get(k, d)`, is `m.get(k) ?? d`,
    /// and two for one range, `xs.slice(a, b)`, are `xs.slice(a..b)`; one too few names the
    /// parameter left out.
    pub(super) fn args_of(
        &mut self,
        fd: &decls::FnDecl,
        recv: Option<&TArg>,
        args: &[CallArg],
        formals: &[Formal<'_>],
        span: Span,
    ) -> super::counted::BoundArgs {
        let (out, mut said) = self.said_in(|cx| cx.args(recv, args, formals, span));
        let counted = (said.first()).is_some_and(|m| m.code == cpl_diag::codes::WRONG_ARG_COUNT)
            && args.iter().all(|a| a.label.is_none());
        let one = counted && said.len() == 1 && args.len() == formals.len() + 1;
        let one_short = counted && said.len() == 1 && args.len() + 1 == formals.len();
        let found =
            if let ([.., prev, last], true) = (args, one && self.optional_of(&fd.ret).is_some()) {
                let d = self.text(last.value_at());
                let call = format!("{}) ?? {d}", self.text(Span::new(span.start, prev.at.end)));
                let edits = vec![
                    (Span::new(prev.at.end, last.at.end), String::new()),
                    (Span::new(span.end, span.end), format!(" ?? {d}")),
                ];
                Some((cpl_diag::habits::MAP_GET_DEFAULT.say(&[&call]), call, edits))
            } else if let ([a, b], [f], true) = (args, formals, counted) {
                let (lo, hi) = (self.text(a.value_at()), self.text(b.value_at()));
                let call = format!(
                    "{}{lo}..{hi})",
                    self.text(Span::new(span.start, a.at.start))
                );
                let edits = vec![(Span::new(a.at.end, b.at.start), "..".to_string())];
                let range = self.is_range(&f.ty);
                range.then(|| (cpl_diag::habits::SLICE_CALL.say(&[&call]), call, edits))
            } else {
                None
            };
        if let Some((help, call, edits)) = found {
            let fix = cpl_base::msg::Fix::write(
                &call,
                None,
                (edits.into_iter())
                    .map(|(at, t)| (self.b.item.at(at), t))
                    .collect(),
            );
            let msg = &mut said[0];
            msg.help = Some(help);
            msg.fixes.push(fix);
        } else if let (Some(f), true) = (formals.last(), one_short) {
            let sep = if args.is_empty() { "" } else { ", " };
            let call = format!(
                "{}{sep}{})",
                self.text(Span::new(span.start, span.end - 1)),
                f.name
            );
            let help = cpl_diag::habits::LIST_RESIZE.say(&[&fd.name, &f.name, &call]);
            said[0].help = Some(help);
        }
        self.sink.say_all(said);
        out
    }
    /// `b.is_empty` on a type with a `len` and no such member: it is empty when `len == 0`.
    fn empty_by_len(&self, rt: &Ty, name: Called<'_>) -> Option<(String, cpl_base::msg::Fix)> {
        let (tests, len) = cpl_diag::habits::EMPTY_BY_LEN;
        let sized = self.member_named(rt, self.syms.get(len)).is_some();
        (sized && tests.contains(&name.text)).then(|| {
            let fix =
                cpl_base::msg::Fix::replace(self.b.item.at(name.span), &format!("{len} == 0"));
            (
                cpl_diag::habits::UNKNOWN_MEMBER_4.say(&[&self.show(rt)]),
                fix,
            )
        })
    }
    /// `xs.partition_point(t)` where a fn declares `@aka(partition_point)` and takes one test:
    /// that fn searches for where its test turns true, so `t` is flipped.
    fn partition_point(
        &self,
        base: Span,
        name: Called<'_>,
        call: Option<&[CallArg]>,
        span: Span,
    ) -> Option<(String, cpl_base::msg::Fix)> {
        let [arg] = call? else {
            return None;
        };
        let tests = |f: &decls::FnDecl| {
            let need = f.params.iter().filter(|p| p.default.is_none());
            let need: Vec<_> = need.collect();
            matches!(&need[..], [p] if matches!(&p.ty, Ty::Fn(_, ret, _) if **ret == Ty::Bool))
        };
        let f = (self.methods.renamed_from(name.text).into_iter())
            .map(|id| self.items.f(id))
            .find(|f| f.aka.iter().any(|a| a == name.text) && tests(f))?;
        if arg.label.is_some() {
            return None;
        }
        let test = cpl_diag::habits::flipped_test(&self.text(arg.at));
        let written = format!("{}.{}({test})", self.text(base), f.name);
        let fix =
            cpl_base::msg::Fix::replace(self.b.item.at(Span::new(base.start, span.end)), &written);
        Some((cpl_diag::habits::PARTITION_POINT.say(&[&written]), fix))
    }
    /// `a.begin()` on the list or string role's struct: C++'s iterator at the start is the index
    /// `0`, so `a[a.begin() + i]` is `a[0 + i]`.
    fn iterator_index(
        &self,
        rt: &Ty,
        base: Span,
        name: Called<'_>,
        call: Option<&[CallArg]>,
        span: Span,
    ) -> Option<(String, cpl_base::msg::Fix)> {
        let (words, start) = cpl_diag::habits::ITERATOR_START;
        let Ty::Struct(s, ..) = self.shallow(rt) else {
            return None;
        };
        let role = |r| self.role_structs.role_struct(r) == Some(s);
        let listed = role(Role::List) || role(Role::Str);
        if !(listed && call?.is_empty() && words.contains(&name.text)) {
            return None;
        }
        let fix =
            cpl_base::msg::Fix::replace(self.b.item.at(Span::new(base.start, span.end)), start);
        Some((cpl_diag::habits::ITERATOR_INDEX.say(&[]), fix))
    }
    /// `s.isdigit()` on the string role's struct, where a `Char` getter returning `Bool` is named
    /// so or declares `@aka(isdigit)`: a string tests every character, `s.all(c => c.is_digit)`.
    fn str_test(
        &self,
        rt: &Ty,
        base: Span,
        name: Called<'_>,
        call: Option<&[CallArg]>,
        span: Span,
    ) -> Option<(String, cpl_base::msg::Fix)> {
        let Ty::Struct(s, ..) = self.shallow(rt) else {
            return None;
        };
        if Some(s) != self.role_structs.role_struct(Role::Str) || !call.unwrap_or(&[]).is_empty() {
            return None;
        }
        let named = self
            .syms
            .get(name.text)
            .map(|m| self.methods.methods_named(m).to_vec());
        let mut fns = self.methods.renamed_from(name.text);
        fns.extend(named.unwrap_or_default());
        let test = fns.into_iter().map(|f| self.items.f(f)).find(|f| {
            f.getter && f.params.is_empty() && f.self_ty == Some(Ty::Char) && f.ret == Ty::Bool
        })?;
        let written = cpl_diag::habits::str_test(&self.text(base), &test.name);
        let fix =
            cpl_base::msg::Fix::replace(self.b.item.at(Span::new(base.start, span.end)), &written);
        Some((cpl_diag::habits::STR_TEST.say(&[&test.name, &written]), fix))
    }
    /// `m.insert(k, v)` on the map role's struct: C++ keeps a key already there, so the call is
    /// `if k not in m: m[k] = v`.
    fn map_insert(
        &self,
        rt: &Ty,
        base: Span,
        name: Called<'_>,
        call: Option<&[CallArg]>,
        span: Span,
    ) -> Option<(String, cpl_base::msg::Fix)> {
        let [k, v] = call? else {
            return None;
        };
        let Ty::Struct(s, ..) = self.shallow(rt) else {
            return None;
        };
        let map = Some(s) == self.role_structs.role_struct(Role::Map);
        let plain = k.label.is_none() && v.label.is_none();
        if !(map && plain && cpl_diag::habits::MAP_INSERT_CALL.contains(&name.text)) {
            return None;
        }
        let (m, k, v) = (self.text(base), self.text(k.at), self.text(v.at));
        let written = cpl_diag::habits::map_insert(&m, &k, &v);
        let fix =
            cpl_base::msg::Fix::replace(self.b.item.at(Span::new(base.start, span.end)), &written);
        let help = cpl_diag::habits::MAP_INSERT.say(&[&m, &k, &v, &name.text, &written]);
        Some((help, fix))
    }
    /// `x.toFixed(2)` on a float: its text is the interpolation `"{x:.2}"`.
    fn float_text(
        &self,
        rt: &Ty,
        base: Span,
        name: Called<'_>,
        call: Option<&[CallArg]>,
        span: Span,
    ) -> Option<(String, cpl_base::msg::Fix)> {
        let [arg] = call? else {
            return None;
        };
        let digits = self.text(arg.at);
        let float = self.shallow(rt) == Ty::F64 && arg.label.is_none();
        let literal = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
        if !(float && literal && cpl_diag::habits::FLOAT_TEXT_CALL.contains(&name.text)) {
            return None;
        }
        let written = cpl_diag::habits::float_text(&self.text(base), &digits);
        let fix =
            cpl_base::msg::Fix::replace(self.b.item.at(Span::new(base.start, span.end)), &written);
        Some((cpl_diag::habits::FLOAT_TEXT.say(&[&written]), fix))
    }
    /// `a.index(x)` where `a` has positions and no such member: the first key holding `x`.
    fn index_of_call(
        &self,
        rt: &Ty,
        base: Span,
        name: Called<'_>,
        call: Option<&[CallArg]>,
        span: Span,
    ) -> Option<(String, cpl_base::msg::Fix)> {
        let (words, keys) = cpl_diag::habits::INDEX_OF_CALL;
        let [arg] = call? else {
            return None;
        };
        let keyed = self.member_named(rt, self.syms.get(keys)).is_some();
        if !(keyed && arg.label.is_none() && words.contains(&name.text)) {
            return None;
        }
        let (recv, x) = (self.text(base), self.text(arg.at));
        let written = cpl_diag::habits::index_of_call(&recv, &x);
        let fix =
            cpl_base::msg::Fix::replace(self.b.item.at(Span::new(base.start, span.end)), &written);
        Some((cpl_diag::habits::INDEX_OF.say(&[&written]), fix))
    }
    /// `x.m(a)` where `x` has no `m` but `a`'s type has one taking a value like `x`: the call is
    /// the other way round, `a.m(x)` (`words.join(", ")`).
    fn called_on_arg(
        &mut self,
        rt: &Ty,
        base: Span,
        name: Called<'_>,
        call: Option<&[CallArg]>,
        span: Span,
    ) -> Option<(String, cpl_base::msg::Fix)> {
        let [arg] = call? else {
            return None;
        };
        let call::ArgValue::Written(e) = &arg.value else {
            return None;
        };
        let fns = self
            .methods
            .methods_named(self.syms.get(name.text)?)
            .to_vec();
        let at = self.probe(|s| s.expr_as_typed(e, None).ty);
        let fits = |f: &FnId| {
            let fd = self.items.f(*f);
            fd.params.len() == 1
                && !matches!(fd.self_ty, Some(Ty::Param(_)) | None)
                && !matches!(at, Ty::Error(_) | Ty::Var(_))
                && !self.self_fits(*f, rt)
                && self.self_fits(*f, &at)
        };
        fns.iter().find(|f| fits(f))?;
        let written = format!("{}.{}({})", self.text(arg.at), name.text, self.text(base));
        let fix =
            cpl_base::msg::Fix::replace(self.b.item.at(Span::new(base.start, span.end)), &written);
        let help = cpl_diag::habits::JOIN_RECEIVER.say(&[&name.text, &self.show(&at), &written]);
        Some((help, fix))
    }
    /// `p.first` on a tuple, unless a fn of its own type is named so: C++'s pair names its parts,
    /// a tuple numbers them, so the fix is `p.0`.
    pub(super) fn pair_part(
        &self,
        rt: &Ty,
        found: Option<&decls::Member>,
        name: Called<'_>,
    ) -> Option<(Msg, String)> {
        let Ty::Struct(s, ..) = self.shallow(rt) else {
            return None;
        };
        let n = self.items.s(s).fields.len();
        let generic = |m: &FnId| matches!(self.items.f(*m).self_ty, Some(Ty::Param(_)));
        let own = found.is_some_and(|x| !matches!(x, decls::Member::Method(m, ..) if generic(m)));
        let part = cpl_diag::habits::PAIR_PARTS
            .iter()
            .position(|p| *p == name.text);
        let i = part.filter(|&i| i < n && self.is_tuple(s) && !own)?;
        let text = cpl_diag::msgs::check::UNKNOWN_FIELD_A_TUPLE_HAS_NO.say(&[&name.text]);
        let mut msg = Msg::verdict(cpl_diag::codes::UNKNOWN_FIELD, text);
        msg.fixes.push(cpl_base::msg::Fix::new(
            cpl_diag::habits::MEMBER_ADVICE_4.say(&[&i]),
            vec![(self.b.item.at(name.span), i.to_string())],
        ));
        Some((msg, cpl_diag::habits::MEMBER_ADVICE_3.say(&[&(n - 1)])))
    }
    /// `p.x` on a tuple: its parts have numbers, not names, `.0` to its last.
    fn tuple_parts(&self, rt: &Ty) -> Option<String> {
        let Ty::Struct(s, ..) = self.shallow(rt) else {
            return None;
        };
        let n = self.items.s(s).fields.len();
        (self.is_tuple(s) && n > 0).then(|| cpl_diag::habits::TUPLE_PARTS.say(&[&(n - 1)]))
    }
    /// `x in s` where `s`'s type lacks the `in` trait yet has a member or extension of the trait
    /// fn's name: `in` is sub-linear only, and the scan it means is `s.contains(x)` (R12.4.7).
    /// Reports it, and gives its error node.
    pub(super) fn scan_for_in(
        &mut self,
        x: &TExpr,
        s: &TExpr,
        op: &CmpOp,
        span: Span,
    ) -> Option<TExpr> {
        let traits =
            (self.syms.get("in")).map_or_else(Vec::new, |op| self.rows.operator_traits(op));
        let (tr, n) =
            (traits.into_iter()).find_map(|tr| Some((tr, self.rows.operator_method(tr)?.0)))?;
        let needle = self.needle_ty(x, s, tr);
        let r = decls::TraitRef {
            tr,
            args: vec![self.zonk(&needle)],
        };
        let scans =
            self.member_named(&s.ty, Some(n)).is_some() || self.method_for(n, &s.ty).is_some();
        let broken = self.mentions_error(&x.ty) || self.mentions_error(&s.ty);
        if !scans || broken || self.unknown(&s.ty) || self.impls().holds(&self.zonk(&s.ty), &r) {
            return None;
        }
        let (l, rs) = (self.text(x.span), self.text(s.span));
        let rs = match rs.contains(char::is_whitespace) {
            true => format!("({rs})"),
            false => rs.to_string(),
        };
        let scan = format!(
            "{}{rs}.{}({l})",
            if *op == CmpOp::NotIn { "not " } else { "" },
            self.syms.text(n)
        );
        let (shown, trn) = (self.show(&s.ty), self.items.t(tr).name.clone());
        let text = cpl_diag::msgs::check::MISSING_IMPL_DOES_NOT_IMPLEMENT.say(&[&shown, &trn]);
        let mut msg = Msg::verdict(cpl_diag::codes::MISSING_IMPL, text);
        msg.fixes.push(cpl_base::msg::Fix::new(
            cpl_diag::habits::LIST_IN_2.say(&[&scan]),
            vec![(self.b.item.at(Span::new(x.span.start, s.span.end)), scan)],
        ));
        let help = Some(cpl_diag::habits::LIST_IN.say(&[]));
        Some(Self::error_said(span, self.fail_help(span, msg, help)))
    }
}

/// `m.word(args)` on a name: the name, the word and the arguments.
fn member_call(e: &next::Expr) -> Option<(String, String, Vec<next::Arg>)> {
    let next::Expr::Call(c) = super::index::unparen(e.clone()) else {
        return None;
    };
    let Some(next::Expr::Field(callee)) = c.callee() else {
        return None;
    };
    let Some(next::Expr::Name(n)) = callee.base() else {
        return None;
    };
    let args = c.args().map(|l| l.args().collect()).unwrap_or_default();
    Some((
        n.ident()?.text().to_string(),
        callee.name()?.text().to_string(),
        args,
    ))
}

/// A call of a name that reads the input in another language.
fn reads_input(e: &next::Expr) -> bool {
    let next::Expr::Call(c) = e else {
        return false;
    };
    let Some(next::Expr::Name(n)) = c.callee() else {
        return false;
    };
    (n.ident()).is_some_and(|i| cpl_diag::habits::READS_INPUT.contains(&i.text()))
}
