//! A tool build's root (R06.4.17, R06.4.3): the shape a `@test` or `@interactor` fn has, and
//! the error for one the program does not have.

use super::*;
use cpl_base::ids::SourceId;
use cpl_syntax::grammar::Decorator;

/// The error for a `tool` fn the build asks for that the program does not have.
pub(super) fn no_tool_fn(tool: Decorator, name: &str) -> Msg {
    use cpl_diag::msgs::ir::{
        UNRESOLVED_NAME_NO_INTERACTOR_FN_NAMED, UNRESOLVED_NAME_NO_TEST_FN_NAMED,
    };
    let said = match tool {
        Decorator::Check | Decorator::Gen | Decorator::Alt => {
            return Msg::verdict(
                cpl_diag::codes::UNRESOLVED_NAME,
                format!("no `@{}` fn named `{name}`", tool.name()),
            )
        }
        Decorator::Interactor => UNRESOLVED_NAME_NO_INTERACTOR_FN_NAMED,
        _ => UNRESOLVED_NAME_NO_TEST_FN_NAMED,
    };
    Msg::verdict(cpl_diag::codes::UNRESOLVED_NAME, said.say(&[&name]))
}

/// Whether `p` is what an `@interactor` fn may take: the `@role(interactor)` struct `solution`,
/// lent `mut` (R06.4.3).
fn is_the_solution(p: &decls::Param, solution: Option<StructId>) -> bool {
    p.mutable
        && matches!((&p.ty, solution), (Ty::Struct(d, args, _), Some(s)) if *d == s && args.is_empty())
}

/// Whether `@interactor` fn `f` takes the solution: one `mut Interactor` and nothing else.
pub(super) fn takes_the_solution(f: &decls::FnDecl, solution: Option<StructId>) -> bool {
    f.self_ty.is_none() && matches!(f.params.as_slice(), [p] if is_the_solution(p, solution))
}

/// E0328 for `tool` fn `f`, named at `at`, when it takes or returns what its tool does not
/// give or keep: a `@test` takes nothing, an `@interactor` nothing or the solution, and neither
/// returns a value.
pub(super) fn misshapen(
    tool: Decorator,
    f: &decls::FnDecl,
    at: &SourceId,
    solution: Option<StructId>,
    show: impl Fn(&Ty) -> String,
) -> Option<Msg> {
    use cpl_diag::msgs::check::{
        BAD_INTERACTOR_HELP, BAD_INTERACTOR_RETURNS, BAD_INTERACTOR_TAKES, BAD_TOOL_FN_HELP,
        BAD_TOOL_FN_RETURNS, BAD_TOOL_FN_TAKES,
    };
    if tool == Decorator::Check {
        // Parameters are diagnosed by declarations (E0303).
        return (!matches!(f.ret, Ty::Unit | Ty::Bool)).then(|| {
            Msg::at(
                at.clone(),
                Msg::verdict(
                    cpl_diag::codes::BAD_TOOL_FN,
                    format!(
                        "a `@check` fn returns `Bool` or nothing, found `{}`",
                        show(&f.ret)
                    ),
                ),
            )
        });
    }
    let judge = tool == Decorator::Interactor;
    // A free fn's `self` is a parameter too, kept apart because it names the type extended.
    let param = f
        .self_ty
        .as_ref()
        .map(|_| f.self_name.as_str())
        .or_else(|| {
            (f.params.iter().enumerate())
                .find(|(i, p)| !(judge && *i == 0 && is_the_solution(p, solution)))
                .map(|(_, p)| p.name.as_str())
        });
    // The decorator and the `cpl` subcommand that runs its fns share a name.
    let name = tool.name();
    let text = match (param, &f.ret, judge) {
        (Some(p), _, true) => BAD_INTERACTOR_TAKES.say(&[&f.name, &p]),
        (Some(p), _, false) => BAD_TOOL_FN_TAKES.say(&[&name, &f.name, &p, &name]),
        (None, Ty::Unit, _) => return None,
        (None, ret, true) => BAD_INTERACTOR_RETURNS.say(&[&f.name, &show(ret)]),
        (None, ret, false) => BAD_TOOL_FN_RETURNS.say(&[&name, &f.name, &show(ret), &name]),
    };
    let help = match judge {
        true => BAD_INTERACTOR_HELP.say(&[]),
        false => BAD_TOOL_FN_HELP.say(&[&name]),
    };
    Some(Msg {
        help: Some(help),
        ..Msg::at(at.clone(), Msg::verdict(cpl_diag::codes::BAD_TOOL_FN, text))
    })
}

/// A tool build's root (R06.4.17, R06.4.3): which tool, the fn name the build asks for, and
/// that fn and where its name is, once found among the program's fns.
pub(super) struct Rooted {
    pub tool: Decorator,
    pub name: String,
    pub found: Option<(FnId, SourceId)>,
}

impl Rooted {
    pub fn new(tool: Decorator, name: String) -> Rooted {
        Rooted {
            tool,
            name,
            found: None,
        }
    }

    /// What a build for `entry` roots: nothing for a whole program's run.
    pub fn of(entry: Entry) -> Option<Rooted> {
        match entry {
            Entry::Program | Entry::Swapped { .. } | Entry::Cold | Entry::Laws => None,
            Entry::Generator(name) => Some(Rooted::new(Decorator::Gen, name)),
            Entry::Alt(name) => Some(Rooted::new(Decorator::Alt, name)),
            Entry::Checker(name) => Some(Rooted::new(Decorator::Check, name)),
            Entry::Test(name) => Some(Rooted::new(Decorator::Test, name)),
            Entry::Interactor(name) => Some(Rooted::new(Decorator::Interactor, name)),
        }
    }
}

/// The call a tool build ends with, checked as any call of its fn is and sited at the fn's name:
/// handed a fresh `Interactor()` when it is an `@interactor` that takes the solution. A fn E0328
/// is on for what it takes has no call; a name the program has no fn for is an error.
pub(super) fn call_root(cx: &mut Infer<'_>, root: &Rooted, out: &mut Vec<TStmt>) {
    let Some((id, at)) = &root.found else {
        cx.sink.say(no_tool_fn(root.tool, &root.name));
        return;
    };
    let f = cx.items.f(*id);
    let solution = cx.role_structs.role_struct(Role::Interactor);
    let takes = root.tool == Decorator::Interactor && takes_the_solution(f, solution);
    if !takes && (!f.params.is_empty() || f.self_ty.is_some()) {
        return;
    }
    let outer = std::mem::replace(&mut cx.b.item, at.item.clone());
    out.push(TStmt::Item(at.item.clone()));
    let mut args = Vec::new();
    if let (true, Some(s)) = (takes, solution) {
        let v = cx.construct(s, Vec::new(), Vec::new(), &[], at.span, None);
        let (hold, place) = cx.held(v);
        out.extend(hold);
        args.push(call::CallArg {
            mutable: true,
            ..call::CallArg::held(None, place, at.span)
        });
    }
    let fr = cx.fnref(*id, Vec::new(), Vec::new(), at.span);
    let call = cx.call_fn(fr, None, &args, at.span, None);
    if root.tool == Decorator::Check && call.ty == Ty::Bool {
        out.push(TStmt::Assert(
            call,
            "checker returned false".into(),
            at.span,
            CheckKind::Assert,
            None,
        ));
    } else {
        out.push(TStmt::Expr(call));
    }
    cx.b.item = outer;
}

/// The program a check builds.
#[derive(Clone, Copy)]
pub(super) struct Built {
    pub(super) module: ModId,
    /// A stress build's inner alternate: calls of the first fn call the second (Rstress.1).
    pub(super) swap: Option<(FnId, FnId)>,
    /// A stress build with caches cold: no call lends its receiver for `@cache` writes alone.
    pub(super) cold: bool,
    /// A stress build sampling laws: each value a constructor makes of a type with laws goes
    /// through the `@role(law_sample)` fn.
    pub(super) laws: bool,
}

impl Infer<'_> {
    /// In a build sampling laws, a made value of a type with laws, passed through the
    /// `@role(law_sample)` fn: that traps naming the first law its samples break (R08.3.3).
    pub(super) fn sampled(&mut self, made: TExpr) -> TExpr {
        let lawful = self
            .rows
            .role_trait(Role::Lawful)
            .filter(|_| self.program.laws);
        let Some(tr) = lawful else { return made };
        // The type its laws draw samples of: a law's samples are one `List` of it.
        let list = self.role_structs.role_struct(Role::List);
        let impls = self.impls();
        let sample = (impls.impls_fitting(tr, &made.ty))
            .filter(|im| !im.blanket())
            .find_map(|im| {
                let targs = impls.fits_impl(im, &made.ty)?;
                let s = Subst {
                    tys: &targs,
                    sets: &[],
                }
                .ty(im.trait_.args.first()?);
                let Ty::Struct(l, a, _) = self.shallow(&s) else {
                    return None;
                };
                (Some(l) == list).then(|| a.first().cloned()).flatten()
            });
        let Some(t) = sample else { return made };
        let (ty, span) = (made.ty.clone(), made.span);
        let f = self.rows.role_fn(Role::LawSample);
        let mut pre = Vec::new();
        let held = self.hold_owned(made, "sampled", &mut pre);
        let check = self.marked_call_with(f, vec![ty, t], "law_sample", vec![held.clone()], span);
        pre.push(TStmt::Expr(check));
        super::expr::block(pre, held)
    }
}
