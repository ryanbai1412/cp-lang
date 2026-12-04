//! A fn's result mode from its signature: owned, a read lend of named parameters, or a lender's
//! writable place; a generator's items alike (R05.5, R05.6, R05.9.2, decision 763).
use super::forms::{BodyForm, FnForm};
use super::tyconv::{conv_form, TyCx};
use crate::diag::Msg;
use crate::sym::Sym;
use cpl_base::ids::ItemId;
use cpl_ty::ty::Ty;

pub(super) struct Result {
    pub ret: Ty,
    /// A generator's items (`false`) or a lender's place (`true`), run in the caller's body.
    pub region: Option<(bool, Ty)>,
    /// The parameters a read lend borrows, receiver first.
    pub lends: Option<Vec<usize>>,
}

/// `f`'s written result, or `None` when it writes none.
pub(super) fn of(
    cx: &mut TyCx,
    f: &FnForm,
    receiver: Option<Sym>,
    params: &[Sym],
    item: &ItemId,
    errors: &mut Vec<Msg>,
) -> Option<Result> {
    let t = f.ret.as_ref()?;
    let ty = conv_form(cx, t, errors);
    let r = match &f.lends {
        Some((true, _)) if !f.yields => Result {
            ret: Ty::Unit,
            region: Some((true, ty)),
            lends: None,
        },
        Some((mutable, sources)) => {
            if *mutable {
                let code = cpl_diag::codes::BAD_PROJECTION;
                let text = "a generator yields owned or read-lent items, not places";
                errors.push(Msg::at(
                    item.at(f.span),
                    Msg::verdict(code, text.to_string()),
                ));
            }
            let lends = Some(sources_of(cx, sources, receiver, params, item, errors));
            match f.yields {
                true => Result {
                    ret: Ty::Unit,
                    region: Some((false, ty)),
                    lends,
                },
                false => Result {
                    ret: ty,
                    region: None,
                    lends,
                },
            }
        }
        None if f.yields => Result {
            ret: Ty::Unit,
            region: Some((false, ty)),
            lends: None,
        },
        None => Result {
            ret: ty,
            region: None,
            lends: None,
        },
    };
    Some(r)
}

/// The positions of the parameters `lends(..)` names; a bare `lends` names the receiver of a
/// method, else every parameter, of which only the heap ones lend (decision 770).
fn sources_of(
    cx: &TyCx,
    sources: &[(Sym, cpl_diag::Span)],
    receiver: Option<Sym>,
    params: &[Sym],
    item: &ItemId,
    errors: &mut Vec<Msg>,
) -> Vec<usize> {
    let names: Vec<Sym> = receiver.into_iter().chain(params.iter().copied()).collect();
    if sources.is_empty() {
        return match receiver {
            Some(_) => vec![0],
            None => (0..names.len()).collect(),
        };
    }
    let mut from = Vec::new();
    for (s, at) in sources {
        match names.iter().position(|n| n == s) {
            Some(i) => from.push(i),
            None => {
                let text = format!("`{}` is not a parameter", cx.syms.text(*s));
                let msg = Msg::verdict(cpl_diag::codes::UNRESOLVED_NAME, text);
                errors.push(Msg::at(item.at(*at), msg));
            }
        }
    }
    from
}

/// A synthesized field getter or `= self` member, whose result is inferred, hands out its
/// receiver.
pub(super) fn receiver_lent(f: &FnForm) -> Option<Vec<usize>> {
    use crate::synth::SynthBody;
    let synth = matches!(
        f.body,
        BodyForm::Synth(SynthBody::Getter(_) | SynthBody::SelfValue)
    );
    synth.then(|| vec![0])
}

/// `-> (domain C, [C]T)`: each `domain C` is a domain of its own, which the result names. The
/// binders, and each one's name with its domain.
pub(super) type FreshDoms = (Vec<(usize, String)>, Vec<(Sym, Ty)>);
pub(super) fn fresh_doms(
    d: &mut super::Decls,
    item: &ItemId,
    f: &FnForm,
    fname: &str,
) -> FreshDoms {
    let binders = super::forms::fresh_binders(f.ret.as_ref());
    let mut named = Vec::new();
    for (_, c) in &binders {
        let t = d.new_dom(item);
        if let Ty::Dom(i) = t.clone() {
            d.fresh_doms.push((i, format!("{fname}.{c}")));
        }
        let k = d.syms.intern(&format!("${}", d.fresh_doms.len()));
        d.top_doms.insert(k, t.clone());
        named.push((d.syms.intern(c), t));
    }
    (binders, named)
}

/// A fn's `@on_destructure("..", fix: "..")` (R02.5.5): a message, an optional `code:` and
/// `fix:`. On a fn with no result to take apart, or without a message, it is E0505.
pub(super) fn on_destructure(
    item: &ItemId,
    f: &FnForm,
    ret: &Ty,
    region: &Option<(bool, Ty)>,
    errors: &mut Vec<Msg>,
) -> Option<super::Unimplemented> {
    use cpl_syntax::ast::AstNode;
    let x = (f.attrs.iter()).find(|a| a.attr == crate::attrs::Decorator::OnDestructure)?;
    let node = x.node.as_ref()?;
    let bad = |why: &str| {
        Msg::at(
            item.at(node.syntax().span()),
            Msg::verdict(cpl_diag::codes::BAD_LIBRARY_LINT, why.to_string()),
        )
    };
    let said = super::collect::said(item, node, crate::attrs::Decorator::OnDestructure, errors);
    let gives = !matches!(ret, Ty::Unit) || matches!(region, Some((false, _)));
    match said.help {
        _ if !gives => errors.push(bad(
            "`@on_destructure` sits on a fn with a result or a generator: a pattern takes apart what it gives",
        )),
        Some(_) => return Some(said),
        None => errors.push(bad("`@on_destructure` takes a message")),
    }
    None
}
