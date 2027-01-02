//! Why a type is wanted where it is, said beside a mismatch there (check.md 4.3).
use super::*;

/// A type a value is checked against, and what wants it. A caller that cannot yet say why
/// passes `Want::bare`; the coercion it reaches then says no reason.
#[derive(Clone, Copy, Debug)]
pub(super) struct Want<'a> {
    pub(super) ty: &'a Ty,
    pub(super) why: Why,
}

impl<'a> Want<'a> {
    /// A statement's: it gives no value, so no mismatch against it is said.
    pub(super) const UNIT: Want<'static> = Want {
        ty: &Ty::Unit,
        why: Why::Unsaid,
    };
    pub(super) fn new(ty: &'a Ty, why: Why) -> Self {
        Want { ty, why }
    }
    pub(super) fn bare(ty: &'a Ty) -> Self {
        Want::new(ty, Why::Unsaid)
    }
}

/// What wants a type at a place: a mismatch there says it, so the user sees which declaration
/// asked for the type, not only the type.
#[derive(Clone, Copy, Debug)]
pub(super) enum Why {
    /// Nothing more to say than the wanted type.
    Unsaid,
    /// A value its caller already checked fits: the coercion only converts and says nothing.
    Checked,
    /// The argument of fn `.0`'s parameter `.1`.
    Param(FnId, usize),
    /// The receiver of method `.0`.
    Recv(FnId),
    /// The value of struct `.0`'s field `.1`.
    Field(StructId, usize),
    /// The value of context `.0`'s field `.1`, its default or a `with` line's.
    Ctx(decls::ContextId, usize),
    /// The type written at this span of the body, a `let`'s.
    Written(Span),
    /// The result of fn `.0`, the one being checked.
    Ret(FnId),
    /// A value the generator fn `.0` yields, where it is a fn and not a lambda.
    Yields(Option<FnId>),
    /// The place at this span, assigned to.
    Place(Span),
    /// The start of a range, at this span, whose type its other end takes.
    Start(Span),
    /// The other side of a comparison, at this span.
    Beside(Span),
    /// The optional at this span that a `??` falls back from.
    Fallback(Span),
    /// A range's step, always an integer.
    Step,
    /// Each field of type parameter `.0`, filled by one value checked once.
    Walked(usize),
    /// The `if` branch whose value gave the chain its type.
    Branch(Span),
    /// The operand of `-x`, `not x` or `~x`.
    Prefix(UnOp),
    /// An operand of the logic operator `.0`, which takes `Bool`s.
    Infix(BinOp),
    /// A `repeat n:` loop's count.
    Repeat,
    /// A `Raw` buffer's slot.
    Slot,
    /// Parameter `k` of the fn value called.
    Arg(usize),
    /// The position `x` in `D(x)`, for a domain `D`.
    Position,
    /// The start of a `for` loop's range of `Int`s.
    Counted,
    /// An element of a list being built, which holds its type.
    Elem,
    /// The result of a nested fn that writes no `->`, whose parameters are at this span.
    Unwritten(Span),
    /// The unwritten result of the lambda being checked, which its first `return` fixes.
    Open,
    /// The result of a lambda its `return` at this span fixed.
    Returned(Span),
}

impl Infer<'_> {
    /// Inference often visits `else` first. Show a plain disagreement in
    /// source order, at the point the two arms cease to agree.
    pub(super) fn branch_mismatch(
        &self,
        why: Why,
        span: Span,
        have: &Ty,
        want: &Ty,
        mut msg: Msg,
        plain: bool,
    ) -> (Span, Msg) {
        use cpl_diag::msgs::check as m;
        let Why::Branch(other) = why else {
            return (span, msg);
        };
        if !plain
            || msg.code != cpl_diag::codes::TYPE_MISMATCH
            || msg.help.is_some()
            || !msg.fixes.is_empty()
            || msg.labels.len() != 1
            || self.optional_of(have).is_some()
        {
            return (span, msg);
        }
        let (mut a, mut b) = (self.show(have), self.show(want));
        if a == b {
            return (span, msg);
        }
        let at = if span.end <= other.start {
            msg.labels[0] = (self.b.item.at(span), format!("this branch gives `{a}`"));
            other
        } else {
            std::mem::swap(&mut a, &mut b);
            span
        };
        msg.text = m::BRANCH_TYPES.say(&[&a, &b]);
        msg.help = Some(m::COMMON_BRANCH_TYPE.say(&[]));
        (at, msg)
    }

    /// `msg`, a mismatch at `span` against `want`, with what wanted `want`.
    pub(super) fn why_said(&self, why: Why, span: Span, want: &Ty, mut msg: Msg) -> Msg {
        let shown = |n: &str| !n.is_empty() && !n.starts_with('$');
        let w = self.show(want);
        match why {
            Why::Param(f, k) => msg.notes.extend(self.param_said(f, Some(k), &w)),
            Why::Recv(f) => msg.notes.extend(self.param_said(f, None, &w)),
            Why::Field(d, k) => {
                let sd = self.items.s(d);
                if let Some((n, _)) = sd.fields.get(k).filter(|_| shown(&sd.name)) {
                    let n = self.items.text(*n);
                    msg.notes
                        .push(format!("`{}`'s field `{n}` is `{w}`", sd.name));
                }
            }
            Why::Ctx(c, k) => {
                let c = self.items.context(c);
                let n = self.items.text(c.fields[k].name);
                msg.notes
                    .push(format!("context `{}`'s field `{n}` is `{w}`", c.name));
            }
            Why::Written(at) => {
                self.label_unless_in(&mut msg, at, span, "the type is written here".into())
            }
            Why::Place(at) => self.label_unless_in(&mut msg, at, span, format!("this holds `{w}`")),
            Why::Start(at) => {
                let start = format!("the range starts with `{w}`");
                self.label_unless_in(&mut msg, at, span, start)
            }
            Why::Beside(at) => {
                let other = format!("the other side is `{w}`");
                self.label_unless_in(&mut msg, at, span, other)
            }
            Why::Fallback(at) => {
                let from = format!("this is `?{w}`, so the fallback is `{w}` too");
                self.label_unless_in(&mut msg, at, span, from)
            }
            Why::Walked(p) => msg.notes.push(self.fills(p)),
            Why::Branch(at) => {
                let gives = format!("this branch gives `{w}`");
                self.label_unless_in(&mut msg, at, span, gives)
            }
            Why::Open | Why::Returned(_) => {
                if let Why::Returned(at) = self.b.env.ret.1 {
                    let gave = format!("this `return` gives `{w}`");
                    self.label_unless_in(&mut msg, at, span, gave)
                }
            }
            Why::Unwritten(at) => {
                let ret = format!("no `->` is written, so this fn returns `{w}`");
                self.label_unless_in(&mut msg, at, span, ret)
            }
            Why::Position => msg.notes.push(format!("the domain's positions are `{w}`")),
            Why::Counted => (msg.notes).push(format!(
                "a `for` range counts `{w}`s or a domain's positions"
            )),
            Why::Elem => msg.notes.push(format!("the list holds `{w}`")),
            Why::Repeat => msg.notes.push(format!("a `repeat` count is `{w}`")),
            Why::Slot => msg.notes.push(format!("a `Raw` slot is `{w}`")),
            Why::Arg(k) => {
                (msg.notes).push(format!("parameter {} of the fn called is `{w}`", k + 1))
            }
            Why::Prefix(op) => msg.notes.push(format!("`{op}` takes `{w}`")),
            Why::Infix(op) => msg.notes.push(format!("`{op}` takes `{w}`s")),
            Why::Step => msg.notes.push(format!("a range's step is `{w}`")),
            Why::Yields(Some(f)) if shown(&self.items.f(f).name) => {
                let f = &self.items.f(f).name;
                msg.notes.push(format!("`{f}` yields `{w}`"));
            }
            Why::Ret(f) => {
                let fd = self.items.f(f);
                if shown(&fd.name) {
                    msg.notes.push(format!("`{}` returns `{w}`", fd.name));
                }
            }
            Why::Unsaid | Why::Checked | Why::Yields(_) => {}
        }
        msg
    }
    /// A field-wise build's note: one value checked once fills every field of parameter `p`.
    fn fills(&self, p: usize) -> String {
        let t = self.show(&Ty::Param(p));
        format!("this value fills every field of `{t}`")
    }

    /// `return e`: `e` against the body's result; the first to fix a lambda's open result is
    /// what a later mismatch against it points at.
    pub(super) fn return_stmt(&mut self, r: &next::ReturnStmt, out: &mut Vec<TStmt>) {
        let super::Ret(ret, why, _) = self.b.env.ret.clone();
        let open = matches!(self.shallow_ref(&ret), Ty::Var(_));
        let v = r.value().map(|e| self.expr_to(&e, &ret, why));
        if let (true, Why::Open, Some(v)) = (open, why, &v) {
            if !matches!(self.shallow_ref(&ret), Ty::Var(_)) {
                self.b.env.ret.1 = Why::Returned(v.span);
            }
        }
        self.push_return(v, out);
    }
    /// A `return`, noting that the body's result has a value from one.
    pub(super) fn push_return(&mut self, v: Option<TExpr>, out: &mut Vec<TStmt>) {
        self.b.env.ret.2 |= v.is_some();
        out.push(TStmt::Return(v));
    }

    /// Labels `at`, the place in the body that wants the type, unless it holds the mismatch.
    fn label_unless_in(&self, msg: &mut Msg, at: Span, span: Span, text: String) {
        if !at.contains(span) {
            msg.labels.push((self.b.item.at(at), text));
        }
    }

    /// What fn `f`'s parameter `k`, or its receiver for `None`, says it holds, when both have names.
    fn param_said(&self, f: FnId, k: Option<usize>, w: &str) -> Option<String> {
        let shown = |n: &str| !n.is_empty() && !n.starts_with('$');
        let fd = self.items.f(f);
        let (what, p) = match k {
            Some(k) => ("parameter", &fd.params.get(k)?.name),
            None => ("receiver", &fd.self_name),
        };
        (shown(&fd.name) && shown(p)).then(|| format!("`{}`'s {what} `{p}` is `{w}`", fd.name))
    }
    /// `t` as a declaration writes it, its type parameters named by `generics`.
    pub(super) fn show_declared(&self, generics: &[Sym], t: &Ty) -> String {
        let sugar = Sugar {
            option: self.role_structs.role_struct(Role::Option),
            array: self.role_structs.role_struct(Role::Array),
            tuple: &|s| self.is_tuple(s),
        };
        show_ty(
            self.items,
            sugar,
            &self.sticky.domains,
            generics,
            &|t| t.clone(),
            t,
        )
    }
    /// Adding two range values produces Int, but a closed addition bound promises Self.
    pub(super) fn range_add_help(&self, t: &Ty, r: &TraitRef, stated: bool) -> Option<String> {
        if !t.is_int_range()
            || !self
                .rows
                .operator_traits(self.syms.get("+")?)
                .contains(&r.tr)
        {
            return None;
        }
        let advice = if stated {
            "use `Int` as the type argument so the sum can leave the input range"
        } else {
            "addition can leave this range. Store values as `Int` and check the input separately, \
             e.g. `let a: [I]Int = read<[I]0..=n>()`"
        };
        Some(advice.into())
    }
    /// For a bound fn `f` states on its type parameter `i`, the parameter that takes that type
    /// and the bound as `f` writes it: `Graph.directed(3, ..)` lacking `Indexed` is told
    /// `es` is an `S: Indexed<E, R>`, not only that `Int` lacks it.
    pub(super) fn stated_on(&self, why: Origin, r: &TraitRef) -> Option<String> {
        let Origin::Stated(f, i) = why else {
            return None;
        };
        let fd = self.items.f(f);
        let exactly = (fd.params.iter()).find(|p| p.ty == Ty::Param(i));
        let p = exactly.or_else(|| (fd.params.iter()).find(|p| unify::mentions(&p.ty, i)))?;
        let shown = |n: &str| !n.is_empty() && !n.starts_with('$');
        let declared = |t: &Ty| self.show_declared(&fd.generics, t);
        let written = (fd.bounds.iter()).find(|(j, b)| *j == i && b.tr == r.tr)?;
        // Its associated types, its last arguments, are the impl's to say, not the bound's.
        let td = self.items.t(r.tr);
        let args: Vec<String> = td.inputs(&written.1.args).iter().map(declared).collect();
        let tr = &td.name;
        let bound = if args.is_empty() {
            tr.clone()
        } else {
            format!("{tr}<{}>", args.join(", "))
        };
        (shown(&fd.name) && shown(&p.name)).then(|| {
            format!(
                "`{}`'s parameter `{}` is `{}`, where `{}: {bound}`",
                fd.name,
                p.name,
                declared(&p.ty),
                declared(&Ty::Param(i)),
            )
        })
    }
    /// Says `msg` at `at` with its help, and what `stated_on` found: the help when there is no
    /// other, else a note.
    pub(super) fn say_stated(
        &mut self,
        at: SourceId,
        msg: Msg,
        help: Option<String>,
        stated: Option<String>,
    ) -> Cause {
        let mut msg = Msg::at(at, msg);
        match help {
            None => msg.help = stated,
            help => {
                msg.help = help;
                msg.notes.extend(stated);
            }
        }
        self.push_said(msg)
    }
}

impl super::Ret {
    /// A body's result `ty` that `why` wants, which no `return` has given a value yet.
    pub(super) fn new(ty: Ty, why: Why) -> Self {
        super::Ret(ty, why, false)
    }
}
