//! A call's parameters as it binds its arguments to them: a fn's, a constructor's fields, or a
//! fn value's.
use super::call::{ArgValue, CallArg};
use super::expr::named_params;
use super::*;

impl TArg {
    /// Values start as reads. Finishing the call marks the ones passed
    /// to `var` parameters once the callee and argument order are final.
    pub(super) fn read(value: TExpr) -> Self {
        Self::Value(ByValue::Read, value)
    }

    pub fn expr(&self) -> &TExpr {
        match self {
            Self::Value(_, e) | Self::Mut(e) => e,
        }
    }
}

/// A parameter as a call binds it.
pub(super) struct Formal<'d> {
    pub label: &'d str,
    /// What its fn's body calls it.
    pub name: &'d str,
    /// A jagged parameter's written range (`k: 0..=n`), read with each earlier parameter's name
    /// bound to its argument.
    pub written: Option<next::Type>,
    pub ty: Ty,
    pub mutable: bool,
    /// A `var` parameter, which takes ownership of its argument.
    pub owned: bool,
    /// Written `List<T>` or `Str`: a lent view does not fill it (R07.4.17).
    pub grows: bool,
    pub named_only: bool,
    pub variadic: bool,
    /// Its expression, read in the module and with spans from the item that declares it, and
    /// the types the declaration's type parameters stand for at this call.
    pub default: Option<DefaultAt<'d>>,
    /// What a label naming it names: its fn's parameter or its struct's field.
    pub names: Option<Resolution>,
    /// What wants its type, said with a mismatch of its argument.
    pub why: super::why::Why,
}

/// A default's expression, its module and item, its type parameters' types at the call, and
/// the struct whose own fn it is, whose type parameters' defaults settle what the call left open.
pub(super) type DefaultAt<'d> = (next::Expr, ModId, ItemId, Vec<(Sym, Ty)>, Option<StructId>);

impl<'d> Formal<'d> {
    /// Parameter `k` of a fn value: a nested fn's is labelled by its name; a lambda's has none.
    pub(super) fn positional(
        k: usize,
        name: &'d str,
        written: Option<next::Type>,
        ty: Ty,
    ) -> Formal<'d> {
        let (ty, mutable) = match ty {
            Ty::Mut(t) => (*t, true),
            t => (t, false),
        };
        Formal {
            why: Why::Arg(k),
            label: name,
            name,
            written,
            ty,
            mutable,
            owned: false,
            grows: false,
            named_only: false,
            variadic: false,
            default: None,
            names: None,
        }
    }
}

/// Named arguments do not advance the positional cursor. Both optional
/// place selection and argument checking must skip named-only parameters.
pub(super) fn parameter_slot(
    formals: &[Formal<'_>],
    next: &mut usize,
    arg: &CallArg,
) -> Option<usize> {
    if let Some(label) = &arg.label {
        return formals.iter().position(|p| p.label == label);
    }
    while formals.get(*next).is_some_and(|p| p.named_only) {
        *next += 1;
    }
    let slot = *next;
    *next += 1;
    (slot < formals.len()).then_some(slot)
}

impl Infer<'_> {
    /// The slot argument `k`, `a`, fills, its mark checked against that parameter.
    pub(super) fn slot_of(
        &mut self,
        a: &CallArg,
        k: usize,
        slot: &[Option<usize>],
        formals: &[Formal<'_>],
    ) -> Option<usize> {
        let i = slot.iter().position(|s| *s == Some(k))?;
        self.arg_mark(a, &formals[i]);
        Some(i)
    }
    fn removed_scan(&mut self, callee: Span, args: &[CallArg], span: Span) -> Option<()> {
        let [op, seq] = args else { return None };
        if args.iter().any(|a| a.mutable || a.label.is_some()) {
            return None;
        }
        let mut receiver = self.text(self.at(seq.written()?));
        if !super::member::postfix_safe(&receiver) {
            receiver = format!("({receiver})");
        }
        let scan = cpl_diag::habits::suffix_scan(&self.text(callee), &self.text(op.at), &receiver)?;
        let at = self.b.item.at(callee);
        let target = self.b.item.at(span);
        let msg = self.sink.latest_mut(|m| {
            m.code == cpl_diag::codes::UNRESOLVED_NAME && m.at.as_ref() == Some(&at)
        })?;
        msg.help = Some(format!("write `{scan}`"));
        msg.fixes = vec![cpl_base::msg::Fix::replace(target, &scan)];
        Some(())
    }

    /// The arguments of a call whose callee is an error: what they show of another language.
    pub(super) fn unresolved_args(&mut self, callee: Span, args: &[CallArg], span: Span) {
        self.removed_scan(callee, args, span);
        self.line_read(callee, args);
        self.address_unresolved(args);
    }
    /// The mark on argument `a` to `formal` (R05.2.3). C's `&a` gets one E0503 with the mark
    /// the parameter's mode asks for: `mut a` for a `mut` one, none for a lent or `var` one. A
    /// `mut` mark on a parameter that isn't `mut` is E0402.
    pub(super) fn arg_mark(&mut self, a: &CallArg, formal: &Formal<'_>) {
        let Some((mark, address, value)) = mark_of(a) else {
            return;
        };
        let name = self.text(value);
        let edits = |prefix: &str| {
            vec![(
                self.b.item.at(Span::new(mark.start, value.start)),
                prefix.to_string(),
            )]
        };
        use cpl_base::msg::Fix;
        let fix = match (address, formal.mutable, formal.owned) {
            (true, true, _) => Fix::write(
                &format!("mut {name}"),
                Some("the fn gets the variable itself"),
                edits("mut "),
            ),
            (true, false, false) => Fix::new(cpl_diag::habits::C_ADDRESS_2.say(&[]), edits("")),
            (true, false, true) => Fix::new(cpl_diag::habits::VAR_ADDRESS, edits("")),
            (false, true, _) => return,
            (false, false, _) => Fix::write(&name, None, edits("")),
        };
        if address {
            self.said(mark, &cpl_diag::msgs::foreign::C_ADDRESS, &[]);
        } else {
            self.said(
                mark,
                &cpl_diag::msgs::check::MISSING_MUT_AT_CALL_NOT_A_MUT_PARAM,
                &[&formal.name],
            );
        }
        if let Some(m) = self.sink.last_mut() {
            m.help = Some(fix.title.clone());
            m.fixes.push(fix);
        }
    }
    /// C's `&a` given to a callee nothing names: the help, with no fix, since only the
    /// parameter says which mark it means.
    pub(super) fn address_unresolved(&mut self, args: &[CallArg]) {
        for (mark, _, _) in args.iter().filter_map(mark_of).filter(|m| m.1) {
            self.said(mark, &cpl_diag::msgs::foreign::C_ADDRESS, &[]);
            if let Some(m) = self.sink.last_mut() {
                m.help = Some(cpl_diag::habits::C_ADDRESS.say(&[]));
            }
        }
    }
    /// The parameters of a fn as a call binds them.
    pub(super) fn formals<'d>(
        &self,
        sub: &Subst,
        f: FnId,
        fd: &'d decls::FnDecl,
    ) -> Vec<Formal<'d>> {
        let named = named_params(&fd.generics, sub);
        let owner = match fd.owner {
            Some(decls::Owner::Struct(s)) => Some(s),
            Some(decls::Owner::Trait(_) | decls::Owner::Impl(_)) | None => None,
        };
        (fd.params.iter().enumerate())
            .map(|(k, p)| Formal {
                why: Why::Param(f, k),
                names: (p.label == p.name).then_some(Resolution::Param { fn_: f, index: k }),
                label: &p.label,
                name: &p.name,
                written: (p.written.as_ref())
                    .and_then(|w| self.bodies.node(w))
                    .and_then(next::Type::cast),
                ty: sub.ty(&p.ty),
                mutable: p.mutable,
                owned: p.owned,
                grows: self.grows(&p.ty),
                named_only: p.named_only,
                variadic: p.variadic,
                default: (p.default.as_ref())
                    .and_then(|e| self.bodies.node(e))
                    .and_then(next::Expr::cast)
                    .map(|e| (e, fd.module, fd.item.clone(), named.clone(), owner)),
            })
            .collect()
    }
    /// Records what each label the source writes in `args` names, as `formals` say.
    pub(super) fn resolve_labels(&mut self, args: &[call::CallArg], formals: &[Formal<'_>]) {
        for a in args {
            let (Some(label), Some(at)) = (&a.label, a.label_id) else {
                continue;
            };
            // Named pack entries resolve to fields, even when a field shares the pack name.
            let formal = formals.iter().find(|f| !f.variadic && f.label == label);
            if let Some(names) = formal.and_then(|f| f.names.clone()) {
                self.resolve(at, names);
            }
        }
    }
    fn unsupported_action(&self, first: FnId, given: &[&str]) -> Option<Msg> {
        let decls::Owner::Struct(id) = self.items.f(first).owner? else {
            return None;
        };
        let owner = self.items.s(id);
        if owner.ctor != Some(first) {
            return None;
        }
        let accepted = std::iter::once(first)
            .chain(self.facts.overloads(first).iter().copied())
            .flat_map(|id| self.items.f(id).params.iter().map(|p| p.label.as_str()));
        let help = cpl_diag::habits::unsupported_action(given, accepted)?;
        let mut msg = Msg::verdict(
            cpl_diag::codes::LAW_UNSUPPORTED_SPECIALIZATION,
            format!("`{}` takes no `act:`", owner.name),
        );
        msg.help = Some(help.into());
        Some(msg)
    }

    /// Why no fn of `first`'s name takes a call giving the labels `given` (R06.1.6): E0310 names
    /// the labels; a call with none gives a count or leaves out a label, so E0303 shows the forms.
    pub(super) fn no_form_takes(
        &self,
        first: FnId,
        args: &[CallArg],
        given: &[&str],
        call: (usize, bool),
        span: Span,
    ) -> Msg {
        let n = &self.items.f(first).name;
        if given.is_empty() {
            let form = |f: FnId| {
                let ps: Vec<String> = (self.items.f(f).params.iter())
                    .map(|p| match (p.named_only, p.variadic) {
                        (true, _) => format!("{}: ..", p.label),
                        (false, true) => format!("..{}", p.name),
                        (false, false) => p.name.clone(),
                    })
                    .collect();
                format!("`{n}({})`", ps.join(", "))
            };
            let forms: Vec<String> = (std::iter::once(first))
                .chain(self.facts.overloads(first).iter().copied())
                .map(form)
                .collect();
            let (k, s) = (call.0, if call.0 == 1 { "" } else { "s" });
            let text = format!("no `fn {n}` takes {k} argument{s} without labels");
            let mut msg = Msg::verdict(cpl_diag::codes::WRONG_ARG_COUNT, text);
            msg.help = Some(format!("write {}", forms.join(" or ")));
            return msg;
        }
        if let Some(msg) = self.unsupported_action(first, given) {
            return msg;
        }
        let labels: Vec<String> = given.iter().map(|l| format!("`{l}:`")).collect();
        let text = format!("no `fn {n}` takes {}", labels.join(" and "));
        let mut msg = Msg::verdict(cpl_diag::codes::UNKNOWN_ARG_NAME, text);
        let (help, fix) = self
            .label_habit(first, args, call)
            .or_else(|| self.builder_habit(first, args, span))
            .unzip();
        msg.help = help;
        msg.fixes.extend(fix);
        msg
    }
    fn builder_habit(
        &self,
        first: FnId,
        args: &[CallArg],
        span: Span,
    ) -> Option<(String, cpl_base::msg::Fix)> {
        let [input, output] = args else { return None };
        if input.label.is_some() || input.mutable || output.mutable {
            return None;
        }
        let f = self.items.f(first);
        let replacement = cpl_diag::habits::output_builder(
            &f.item.module,
            &f.name,
            output.label.as_deref()?,
            &self.text(self.at(output.written()?)),
            &self.text(self.at(input.written()?)),
        )?;
        let fix = cpl_base::msg::Fix::replace(self.b.item.at(span), &replacement);
        Some((format!("write `{replacement}`"), fix))
    }

    /// `xs.sorted(key: f)`: a label no fn of `first`'s name takes, which another language gives
    /// the argument a fn of it takes under CP Lang's label.
    pub(super) fn label_habit(
        &self,
        first: FnId,
        args: &[CallArg],
        call: (usize, bool),
    ) -> Option<(String, cpl_base::msg::Fix)> {
        let given: Vec<&str> = (args.iter()).filter_map(|a| a.label.as_deref()).collect();
        let renamed = |a: &CallArg| {
            let (_, ours) = cpl_diag::habits::ARG_NAMES
                .iter()
                .find(|(theirs, _)| a.label.as_deref() == Some(*theirs))?;
            let swapped: Vec<&str> = (given.iter())
                .map(|&g| {
                    if Some(g) == a.label.as_deref() {
                        *ours
                    } else {
                        g
                    }
                })
                .collect();
            decls::overload(self.items, self.facts, first, &swapped, call, self.log)?;
            Some((*ours, a.label_at?))
        };
        let (ours, at) = args.iter().find_map(renamed)?;
        let fix = cpl_base::msg::Fix::replace(self.b.item.at(at), ours);
        Some((cpl_diag::habits::ARG_NAME.say(&[&ours]), fix))
    }
}

/// The mark written on argument `a`, whether it is C's `&`, and where its value is.
fn mark_of(a: &CallArg) -> Option<(Span, bool, Span)> {
    let ArgValue::Written(x) = &a.value else {
        return None;
    };
    let (mark, address) = next::Arg::cast(x.syntax().parent()?)?.mark()?;
    Some((mark, address, x.syntax().span()))
}

/// A call whose count of arguments by position is wrong (R06.1.5): the parameters it takes by
/// position, and the one left out or the labels the rest need.
pub(super) fn count_msg(formals: &[Formal<'_>], slot: &[Option<usize>], args: &[CallArg]) -> Msg {
    let by_pos: Vec<&str> = (formals.iter())
        .filter(|f| !f.named_only)
        .map(|f| f.label)
        .collect();
    let (k, given) = (
        by_pos.len(),
        args.iter().filter(|a| a.label.is_none()).count(),
    );
    let s = if k == 1 { "" } else { "s" };
    let left = (formals.iter().zip(slot)).find(|(f, s)| s.is_none() && f.default.is_none());
    let (text, help) = match left {
        Some((f, _)) if given <= k && f.named_only => (
            format!("`{}` is given only by its label", f.label),
            Some(format!("write `{}: ..`", f.label)),
        ),
        Some((f, _)) if given <= k => (
            format!(
                "this call takes {k} argument{s} ({}), but `{}` is missing",
                by_pos.join(", "),
                f.label
            ),
            None,
        ),
        Some(_) | None => {
            let named: Vec<String> = (formals.iter())
                .filter(|f| f.named_only)
                .map(|f| format!("`{}: ..`", f.label))
                .collect();
            let help = if !named.is_empty() {
                Some(format!("the rest are given by label: {}", named.join(", ")))
            } else if given > k {
                Some(match given - k {
                    1 => "remove the extra positional argument".to_owned(),
                    n => format!("remove the {n} extra positional arguments"),
                })
            } else {
                None
            };
            let ps = if k == 0 {
                String::new()
            } else {
                format!(" ({})", by_pos.join(", "))
            };
            (
                format!("this call takes {k} argument{s} by position{ps}, not {given}"),
                help,
            )
        }
    };
    let mut msg = Msg::verdict(cpl_diag::codes::WRONG_ARG_COUNT, text);
    msg.help = help;
    msg
}
