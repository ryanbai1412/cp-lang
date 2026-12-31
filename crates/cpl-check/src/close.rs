//! `close`, the last phase of a body's check: it settles every type variable the body made
//! (check.md 4.2). Before it, a variable nothing fixed stays open; after it, none is.
use cpl_ty::ty::Cause;

use super::*;
use std::collections::BTreeMap;

impl Infer<'_> {
    /// Defaults and bounds to a fixpoint, then each variable still open in origin order, quiet
    /// once the body said anything. A body's types never wait on
    /// another instance's check: what a walk finds wrong at one instance is that instance's
    /// answer, said at the call that reached it.
    pub(super) fn close_body(&mut self) {
        self.solve();
        loop {
            for (s, targs) in std::mem::take(&mut self.b.close.defaulted) {
                self.settle_defaults(s, &targs);
            }
            self.default_ints();
            self.solve();
            if self.b.close.defaulted.is_empty() && self.b.close.default_int.is_empty() {
                break;
            }
        }
        self.ambiguities();
        self.close_vars();
    }
    /// A variable an omitted default's type or a lambda's unwritten parameter leaves open takes
    /// `Int`, as a literal does (R08.2.11): `K` of `fn new<K: Ord>(by: ?(T -> K) = None)` called
    /// without `by`; `E` of `offline_over(0, [], by: e => (0, 0), ..)`.
    fn default_ints(&mut self) {
        let mut open = Vec::new();
        for t in std::mem::take(&mut self.b.close.default_int) {
            self.open_vars(&t, &mut open);
        }
        for x in open {
            let v = self.shallow(&Ty::Var(x));
            if matches!(v, Ty::Var(_)) && !self.failed(&v) {
                self.trace_var("var.int", x);
                self.guide(&v, &Ty::Int);
            }
        }
    }
    /// Each class of the body's own variables still open becomes the error, in origin order,
    /// reading only the variables a dropped check did not make. A class that remembers a failure
    /// is that error's, silently. One holding an unfixed result-only type argument is said once
    /// at that call (E0806), unless the body said an error since `errs`, which it is taken to be
    /// downstream of until diagnostics carry their causes (check.md 4.3, K3b), or instances
    /// check the body. Any other is unobserved, silently (`len([])`'s item, QUESTIONS.md).
    fn close_vars(&mut self) {
        let own = |x: usize| !self.b.solver.tys.foreign(x);
        let mut classes: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for x in (0..self.b.solver.tys.end()).filter(|&x| own(x)) {
            if let Ty::Var(r) = self.shallow(&Ty::Var(x)) {
                if own(r) {
                    classes.entry(r).or_default().push(x);
                }
            }
        }
        let place = |x: &usize| (self.b.solver.tys[*x].origin.at.span.start, *x);
        let mut open: Vec<Vec<usize>> = classes.into_values().collect();
        open.iter_mut().for_each(|c| c.sort_by_key(place));
        open.sort_by_key(|c| place(&c[0]));
        let quiet = self.sink.body_said();
        let mut said: Vec<(SourceId, Cause)> = Vec::new();
        for class in open {
            let root = self.shallow(&Ty::Var(class[0]));
            let kept = class.iter().filter(|&&x| !self.b.solver.tys[x].dropped);
            let failed = kept
                .clone()
                .find_map(|&x| self.b.solver.tys[x].failed.clone());
            let unfixed = kept
                .clone()
                .find_map(|&x| match self.b.solver.tys[x].origin.kind {
                    VarKind::TypeArg(Generic::Fn(f), k) if self.result_only(f, k) => {
                        Some((self.b.solver.tys[x].origin.at.clone(), f, k))
                    }
                    VarKind::TypeArg(..) | VarKind::Lambda | VarKind::Hole => None,
                    VarKind::Element | VarKind::Diverges => None,
                });
            let origin = self.b.solver.tys[class[0]].origin.at.clone();
            let cause = match unfixed.filter(|_| failed.is_none() && !quiet) {
                Some((at, f, k)) => match said.iter().find(|(s, _)| *s == at) {
                    Some((_, c)) => c.clone(),
                    None => {
                        let c = self.unfixed_targ(at.clone(), f, k);
                        said.push((at, c.clone()));
                        c
                    }
                },
                None => failed.unwrap_or_else(|| self.unobserved(origin)),
            };
            if let Ty::Var(r) = root {
                self.log_var(r);
                self.b.solver.tys[r].solved = Some(Ty::Error(cause));
            }
        }
    }
    /// Whether only a call's result fixes `f`'s type argument `k`: no argument of the call
    /// says it, and the result, or the walk's items, carries it (R01.3.4).
    fn result_only(&self, f: FnId, k: usize) -> bool {
        call::only_in_result(self.items, self.rows, f, k)
            || (self.items.f(f).region.is_some() && !call::given(self.items, f).contains(&k))
    }
    /// What a variable left open at `at` stood for.
    pub(super) fn open_kind(&self, at: &SourceId) -> Option<VarKind> {
        (0..self.b.solver.tys.end())
            .find(|&x| self.b.solver.tys[x].origin.at == *at)
            .map(|x| self.b.solver.tys[x].origin.kind)
    }
    /// A constructor or static method takes its owner's arguments on the type (R08.2.5).
    pub(super) fn unfixed_targ(&mut self, at: SourceId, f: FnId, k: usize) -> Cause {
        let fd = self.items.f(f);
        let g = self.syms.text(fd.generics[k]);
        // Associated types and omitted trait arguments are not writable call arguments.
        if g.contains('.') {
            let text = format!("cannot infer the result type of `{}`", fd.name);
            let verdict = Msg::verdict(cpl_diag::codes::INFERENCE_NEEDS_ANNOTATION, text);
            return self.say(at, verdict, Some("annotate the result type".into()));
        }
        let (name, hint) = match fd.owner {
            Some(Owner::Struct(s)) if k < fd.owner_generics => {
                let sd = self.items.s(s);
                let ty = format!("{}<{}>", sd.name, sd.generics.join(", "));
                (&sd.name, format!("specify `{g}` in `{ty}`"))
            }
            Some(Owner::Struct(_) | Owner::Trait(_) | Owner::Impl(_)) | None => {
                (&fd.name, format!("specify `{g}` explicitly at the call"))
            }
        };
        let text = format!("cannot infer the type argument `{g}` for `{name}`");
        let verdict = Msg::verdict(cpl_diag::codes::INFERENCE_NEEDS_ANNOTATION, text);
        let help = format!("{hint} or annotate the result type");
        self.say(at, verdict, Some(help))
    }
    /// `var xs = []` says nothing of what `xs` holds.
    pub(super) fn unfixed_items(&mut self, at: SourceId) -> Cause {
        let text = "nothing here says what this list holds".to_string();
        let verdict = Msg::verdict(cpl_diag::codes::INFERENCE_NEEDS_ANNOTATION, text);
        let help = "write the type where the value goes, as in `var xs: List<Int> = []`";
        self.say(at, verdict, Some(help.to_string()))
    }
    /// The type parameter a lambda is given to when nothing bounds it: its unwritten parameters
    /// are `Int`s (R08.2.11).
    pub(super) fn open_var(&self, t: Option<&Ty>) -> Option<usize> {
        let Some(Ty::Var(v)) = t else {
            return None;
        };
        (!self.obliged(*v)).then_some(*v)
    }
    /// A lambda whose unwritten parameters took `Int`s, given to a fn's open type parameter
    /// `v`, whose body then said only type verdicts: it is E0806 at the lambda (R08.2.11).
    pub(super) fn no_int_default(
        &mut self,
        before: Option<(usize, super::probe::Mark)>,
        span: Span,
        body: TExpr,
    ) -> TExpr {
        let Some((v, mark)) = before else {
            return body;
        };
        use cpl_diag::codes as c;
        let typed = [
            c::TYPE_MISMATCH,
            c::BAD_OPERANDS,
            c::MISSING_IMPL,
            c::UNSUPPORTED,
        ];
        let only_typed = self.sink.all_since(mark.said, |m| typed.contains(&m.code));
        if !self.erred_since(mark) || !only_typed || self.b.solver.tys.foreign(v) {
            return body;
        }
        let VarKind::TypeArg(Generic::Fn(f), k) = self.b.solver.tys[v].origin.kind else {
            return body;
        };
        let fd = self.items.f(f);
        let (name, g) = (fd.name.clone(), self.syms.text(fd.generics[k]).to_string());
        let from = (fd.params.iter().find(|p| p.ty == Ty::Param(k)))
            .map_or_else(|| name.clone(), |p| p.name.clone());
        self.unsay(mark);
        let text = cpl_diag::msgs::check::FN_VALUE_NO_DEFAULT.say(&[&name, &g, &from]);
        let msg = Msg::verdict(c::INFERENCE_NEEDS_ANNOTATION, text);
        let help = "write the parameters' types, as in `(a: Str, b: Str) => ..`".to_string();
        let said = self.say(self.b.item.at(span), msg, Some(help));
        Self::error_said(body.span, said)
    }
}
