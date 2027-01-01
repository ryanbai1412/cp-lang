//! How an item's signature is built over the other items' answers, read by key, without
//! writing the scope's tables (items.md 7(n)).
use super::bounds::RestTrait;
use super::forms::{AttrForm, BodyForm, FnForm, TyForm};
use super::hidden::Hidden;
use super::*;
use super::{
    attr_rules, collect, Decls, FnFacts, FnId, Named, Owner, Param, ScopeRows, SelfMode, TraitId,
    View,
};
use crate::attrs::Decorator;
use crate::diag::Msg;
use crate::sym::Sym;
use crate::sym::{Added, SymLookup};
use crate::views::{Items, RoleRows, TypeTables};
use cpl_base::ids::{ItemId, SourceId};
use cpl_base::unbuilt::Unbuilt;
use cpl_diag::{codes, Span};
use cpl_ty::roles::Role;
use cpl_ty::ty::Ty;
use std::sync::Arc;

/// What a builder reads of the scope: the other items' rows, aliases and roles by key and the
/// names interned so far. Collect gives its tables; the driver, each read a query.
#[derive(Clone, Copy)]
pub(super) struct SigCx<'a> {
    pub items: &'a dyn Items,
    pub syms: &'a dyn SymLookup,
    pub tables: &'a dyn TypeTables,
    pub roles: &'a dyn RoleRows,
    pub scope: &'a dyn ScopeRows,
}

impl Decls {
    /// Collect's fold of fn `id`'s item-local results into the scope's tables: its row, its marks, its
    /// shapes, its place among the tests, its errors and the top-level ranges its types name.
    pub(super) fn absorb_fn(&mut self, mut out: FnOut) {
        let id = out.id;
        if out.rejected {
            self.rejected_bodies.insert(id);
        }
        self.misdeclared.append(&mut out.misdeclared);
        let item = out.decl.item.clone();
        self.item_fns.entry(item.clone()).or_default().push(id);
        let pushed = self.fns.push(&item, out.decl);
        debug_assert_eq!(pushed, id, "a fn's row is the id building it took");
        let at = self.fns[id].span.clone();
        self.register_tools(
            id,
            out.test.then_some(&at),
            out.interactor.then_some(&at),
            out.checker.then_some(&at),
        );
        self.absorb_marks(id, at, out.marks, &mut out.errors);
        super::shapes::add_shapes(self, id);
        if !out.errors.is_empty() {
            self.item_errors.fns.insert(id, out.errors);
        }
        for r in out.top_ranges {
            if self.top_ranges.iter().any(|t| t.at == r.at) {
                continue;
            }
            let last = (r.reads.iter())
                .filter_map(|&s| self.top_values.iter().rposition(|v| v.name == s))
                .max();
            if let Some(g) = last {
                let item = self.top_values[g].item.clone();
                let after = Arc::make_mut(&mut self.ranges_after);
                after.entry(item).or_default().push(r.at.clone());
            }
            Arc::make_mut(&mut self.top_ranges).push(r);
        }
    }

    /// Collect's fold of fn `fid`'s marks into the scope's tables, an `@operator` met with the
    /// operators before it into `errors`; the driver's fold is per scope, over the signatures.
    pub(super) fn absorb_marks(
        &mut self,
        fid: FnId,
        at: SourceId,
        m: FnMarks,
        errors: &mut Vec<Msg>,
    ) {
        let FnMarks {
            facts,
            ops,
            roles,
            misdeclared,
        } = m;
        if facts.index {
            self.index_fns.push(fid);
        }
        if let Some(ff) = facts.free_form {
            self.free_forms.insert(fid, ff);
        }
        if facts.from_op {
            self.from_op.push(fid);
        }
        for (op, text, x) in ops {
            let msg = if self.operators.iter().any(|(o, _)| *o == op) {
                Some(Msg {
                    help: Some(format!(
                        "`{text}` is its `@operator` trait's: impl that trait"
                    )),
                    ..Msg::verdict(
                        codes::BAD_LIBRARY_LINT,
                        format!(
                            "`@operator(\"{text}\")` on a fn, but a trait already gives `{text}`"
                        ),
                    )
                })
            } else if self.op_fns.iter().any(|(o, _)| *o == op) {
                Some(Msg::verdict(
                    codes::OVERLOAD_BY_TYPE,
                    format!("a second fn marked `@operator(\"{text}\")`"),
                ))
            } else {
                self.op_fns.push((op, fid));
                None
            };
            errors.extend(msg.map(|m| Msg::at(x, m)));
        }
        if facts.coercion {
            self.coercions.push(fid);
        }
        if facts.view {
            self.view_fns.push(fid);
        }
        if facts.pattern {
            self.pattern_fns.push(fid);
        }
        for r in roles {
            match r {
                Ok(Role::Trace) => self.roles.trace.push(fid),
                Ok(r) => {
                    let why = "a second declaration filling one `@role`";
                    let dup = Msg::at(at.clone(), Msg::verdict(codes::DUPLICATE_DEFINITION, why));
                    if let Some(slot) = crate::views::fn_slot(&mut self.roles, &mut self.sugar, r) {
                        collect::once(slot, fid, dup, &mut self.errors);
                    }
                }
                Err(m) => self.errors.push(m),
            }
        }
        if facts.input {
            self.input_fns.push(fid);
        }
        self.misdeclared.extend(misdeclared);
        if let Some(slots) = facts.fresh_slots {
            self.fresh_slots.push((fid, slots));
        }
        if facts.ret_hole {
            self.ret_holes.push(fid);
        }
    }

    pub(super) fn cx(&self) -> SigCx<'_> {
        SigCx {
            items: self,
            syms: &self.syms,
            tables: self,
            roles: self,
            scope: self,
        }
    }
}

/// One item's builder state, read-only over the scope: the names it interns, the next fn row
/// and domain slot it takes, and the fresh domains it made with how each is shown
/// (items.md 7(n)). Until an item is built whole, its counts start where the scope's tables
/// stand.
pub(super) struct ItemOut<'a> {
    pub item: ItemId,
    pub syms: Added<'a>,
    pub fns: u32,
    pub doms: u32,
    pub made: Vec<(u32, String)>,
}

/// What an [`ItemOut`] leaves for the scope's tables.
pub(super) struct ItemMade {
    syms: crate::sym::Syms,
    doms: u32,
    made: Vec<(u32, String)>,
}

impl ItemOut<'_> {
    /// A fresh domain of the item in its next slot, shown as `shown`.
    pub fn fresh_dom(&mut self, shown: String) -> cpl_ty::ty::Ty {
        let nth = self.reserve_doms(1);
        self.made.push((nth, shown));
        cpl_ty::ty::Ty::Dom(cpl_ty::ty::DomId {
            item: self.item.clone(),
            body: None,
            nth,
        })
    }
    /// The next `n` domain slots, by the first.
    pub fn reserve_doms(&mut self, n: u32) -> u32 {
        self.doms += n;
        self.doms - n
    }
    pub fn into_made(self) -> ItemMade {
        ItemMade {
            syms: self.syms.into_added(),
            doms: self.doms,
            made: self.made,
        }
    }
}

impl Decls {
    pub(super) fn item_out(&self, item: &ItemId) -> ItemOut<'_> {
        ItemOut {
            item: item.clone(),
            syms: Added::over(&self.syms),
            fns: self.item_fns.get(item).map_or(0, |fns| fns.len() as u32),
            doms: self.dom_made.get(item).copied().unwrap_or(0),
            made: Vec::new(),
        }
    }
    /// Collect's fold of an item's [`ItemMade`] into the scope's tables.
    pub(super) fn absorb_item(&mut self, item: &ItemId, m: ItemMade) {
        self.syms.join(&m.syms);
        self.dom_made.insert(item.clone(), m.doms);
        for (nth, shown) in m.made {
            self.fresh_dom_at(item, nth, shown);
        }
    }
}

/// Only parameter types introduce implicit single-capital parameters
/// (R02.10.4). A visible type or domain keeps its meaning.
fn fn_generics(
    f: &FnForm,
    outer: &[Sym],
    syms: &mut Added,
    named: impl Fn(Sym) -> bool,
) -> Vec<Sym> {
    let mut generics = [outer, &f.generics[..]].concat();
    for param in &f.params {
        if let Some(ty) = param.ty.as_ref().and_then(TyForm::written) {
            super::tyconv::unnamed(ty, &named, syms, &mut generics);
        }
    }
    generics
}

/// A fn's row bounds and their hidden parameters (R08.4.1).
pub(super) struct FnHeads {
    pub rest_traits: Vec<RestTrait>,
    pub hidden: Hidden,
}

/// Fn form `f`'s [`FnHeads`], each parameter they add pushed to `generics`; `named` is what a
/// name means in its module `names`.
pub(super) fn fn_heads(
    cx: SigCx,
    io: &mut ItemOut,
    (names, named): (&View, &dyn Fn(Sym) -> Option<Named>),
    f: &FnForm,
    generics: &mut Vec<Sym>,
) -> FnHeads {
    // The bounds' traits, each the `j`th of its parameter's, then each `without` a row-bound
    // parameter's record takes, whose trait's associated type is a parameter too (R08.4.1).
    let mut heads: Vec<(Sym, usize, TraitId, usize)> = Vec::new();
    for b in &f.bounds {
        if let Some((n, k)) = super::bound_trait(cx.syms, &b.tr) {
            if let Some(Named::Trait(tr)) = named(n) {
                super::bounds::push_heads(cx, &mut heads, b.param, tr, k);
            }
        }
    }
    let mut rest_traits = Vec::new();
    for (r, form) in super::rests::rest_forms(cx, names, f) {
        let tr = (cx.syms.get(&crate::records::without_name(&form))).and_then(named);
        if let Some(Named::Trait(tr)) = tr {
            let j = heads.iter().filter(|h| h.0 == r).count();
            heads.push((r, j, tr, form.0.len()));
            rest_traits.push(((r, form), (tr, j)));
        }
    }
    let syms = &mut io.syms;
    let hidden = super::hidden::hidden_params(cx, syms, &heads, generics);
    FnHeads {
        rest_traits,
        hidden,
    }
}

/// What a fn's decorators mark beside its row: its own facts, and the `@operator` and `@role`
/// claims its scope meets with every other item's, in the order written (a role `Err` names
/// none).
pub(super) struct FnMarks {
    pub facts: FnFacts,
    pub ops: Vec<(Sym, String, SourceId)>,
    pub roles: Vec<Result<Role, Msg>>,
    pub misdeclared: Vec<(SourceId, cpl_diag::Code, String)>,
}

/// Fn form `f`'s [`FnMarks`] in `item`; a mark misplaced on it goes to `errors`.
pub(super) fn fn_marks(
    syms: &mut Added,
    (f, item): (&FnForm, &ItemId),
    (owner, self_mode): (Option<Owner>, SelfMode),
    missing_defaults: bool,
    binders: &[(usize, String)],
    errors: &mut Vec<Msg>,
) -> FnMarks {
    let has = |a: Decorator| f.attrs.iter().any(|x| x.attr == a);
    let at = |x: &AttrForm| item.at(super::names::attr_at(x, f.span));
    let mut facts = FnFacts {
        index: has(Decorator::Index),
        from_op: has(Decorator::FromOp),
        coercion: has(Decorator::Coerce),
        view: has(Decorator::View),
        pattern: has(Decorator::Pattern),
        input: has(Decorator::Input),
        fresh_slots: (!binders.is_empty()).then(|| binders.iter().map(|b| b.0).collect()),
        ret_hole: matches!(&f.ret, Some(TyForm::Written(t)) if super::tyconv::has_hole(t)),
        ..FnFacts::default()
    };
    for x in f.attrs.iter().filter(|x| x.attr == Decorator::FreeForm) {
        let trait_fn = owner.filter(|_| self_mode != SelfMode::None);
        if let Some(Owner::Trait(tr)) = trait_fn {
            facts.free_form = Some((tr, f.name));
        } else {
            errors.push(Msg::at(at(x), attr_rules::free_form_misplaced()));
        }
    }
    if let Some(p) = f.params.first().filter(|_| has(Decorator::Check)) {
        errors.push(Msg::at(
            item.at(p.name_span),
            attr_rules::check_takes_nothing(),
        ));
    }
    let ops = (f.attrs.iter().filter(|x| x.attr == Decorator::Operator))
        .filter_map(|x| {
            let text = x.str_arg()?;
            Some((syms.intern(&text), text, at(x)))
        })
        .collect();
    let mut roles = Vec::new();
    for x in f.attrs.iter().filter(|x| x.attr == Decorator::Role) {
        match attr_rules::form_role(x) {
            Some(r) if crate::views::fn_role(r) => roles.push(Ok(r)),
            Some(_) => {
                let name = x.attr.name().to_string();
                errors.push(Msg::at(at(x), Unbuilt::Decorator { name }));
            }
            None => roles.push(Err(collect::misplaced_role(item, at(x), None, "fn"))),
        }
    }
    let misdeclared = (missing_defaults.then(|| {
        let fname = syms.text(f.name);
        let msg = format!(
            "getter `{fname}` is read like a field, so each parameter but `self` needs a default"
        );
        let at = item.at(Span::new(f.span.start, f.span.start));
        (at, codes::GETTER_NEEDS_DEFAULTS, msg)
    }))
    .into_iter()
    .collect();
    FnMarks {
        facts,
        ops,
        roles,
        misdeclared,
    }
}

/// A fn's `intrinsic("id")` body: the table entry it names, or why it fits none
/// (R12.14.1, R12.14.5); an unknown id leaves no body to check.
pub(super) struct BuiltIntrinsic {
    pub known: Option<cpl_ops::intrinsic::Intrinsic>,
    pub misdeclared: Vec<(SourceId, cpl_diag::Code, String)>,
    pub rejected: bool,
}

pub(super) fn intrinsic(
    f: &FnForm,
    item: &ItemId,
    fname: &str,
    receiver: Option<&Ty>,
    params: &[Param],
    ret: &Ty,
) -> BuiltIntrinsic {
    use cpl_syntax::ast::{AstNode, Expr, FnBody};
    let mut built = BuiltIntrinsic {
        known: None,
        misdeclared: Vec::new(),
        rejected: false,
    };
    let BodyForm::Written(Some(FnBody::Expr(Expr::Intrinsic(e)))) = &f.body else {
        return built;
    };
    let at = item.at(e.syntax().span());
    if e.is_cpp() {
        if !f.yields && f.lends.is_none() && e.has_cpp_body(*ret == Ty::Unit) {
            return built;
        }
        built.misdeclared.push((
            at,
            cpl_diag::codes::UNSUPPORTED,
            "`@cpp` needs a C++ statement body on a plain function".into(),
        ));
        built.rejected = true;
        return built;
    }
    let n = forms::intrinsic_name(e).unwrap_or_default();
    let code = cpl_diag::codes::UNKNOWN_INTRINSIC;
    built.known = cpl_ops::intrinsic::Intrinsic::named(&n);
    // The table grows only by a decision entry; a program names one of its ids
    // (R12.14.1, R12.14.5).
    if built.known.is_none() {
        let ids: Vec<&str> = (cpl_ops::intrinsic::INTRINSICS.iter())
            .map(|e| e.0)
            .collect();
        let msg = cpl_diag::msgs::check::UNKNOWN_INTRINSIC_NO_INTRINSIC_THE_TABLE
            .say(&[&n, &ids.join(", ")]);
        built.misdeclared.push((at.clone(), code, msg));
        built.rejected = true;
    }
    // A type parameter stands for the entry's types; each call's are checked.
    let fits = |ty: &Ty, want: &str| {
        matches!(ty, Ty::Param(_)) || cpl_ops::intrinsic::entry_fits(ty, want)
    };
    if let Some((want, res)) = cpl_ops::intrinsic::entry_sig(&n) {
        let taken: Vec<&Ty> = (receiver.into_iter())
            .chain(params.iter().map(|p| &p.ty))
            .collect();
        let params_fit =
            taken.len() == want.len() && (taken.iter().zip(want)).all(|(t, w)| fits(t, w));
        if !params_fit || !fits(ret, res) {
            let msg = cpl_diag::msgs::check::UNKNOWN_INTRINSIC_IS_MUST_HAVE_THAT.say(&[
                &n,
                &want.join(", "),
                &res,
                &fname,
            ]);
            built.misdeclared.push((at, code, msg));
        }
    }
    built
}

/// What building a fn leaves beside its row for the scope to fold: the item-local part of
/// its signature (items.md 7(n)).
pub(super) struct FnOut {
    pub id: FnId,
    pub decl: super::FnDecl,
    /// Its body is not checked: an intrinsic's that is declared wrong.
    pub rejected: bool,
    pub misdeclared: Vec<(SourceId, cpl_diag::Code, String)>,
    pub errors: Vec<Msg>,
    pub marks: FnMarks,
    pub test: bool,
    pub interactor: bool,
    pub checker: bool,
    pub top_ranges: Vec<super::TopRange>,
}

/// Fn form `f` of `item`, built reading the scope only: its id and what it adds (items.md 7(n)).
pub(super) fn add_fn(
    scope: SigCx,
    io: &mut ItemOut,
    m: ModId,
    f: &forms::FnForm,
    w: Within,
) -> FnOut {
    use crate::attrs::{DeclKind, Decorator};
    let item = io.item.clone();
    let fid: FnId = scope.scope.fn_id(&item, io.fns);
    let Within {
        owner,
        generics: outer,
        sets: outer_sets,
        self_ty: outer_self,
        sig,
    } = w;
    let names = scope.scope.view(m);
    let doms = scope.scope.doms(m);
    let named = |n: Sym| names.get(&n).copied().filter(|_| !doms.contains_key(&n)); // R11.2.3
    let desugared = trait_typed(f, outer, &named, &mut io.syms);
    let f = desugared.as_ref().unwrap_or(f);
    let fname = io.syms.text(f.name).to_string();
    let known = |n| names.get(&n).is_some() || doms.contains_key(&n);
    let mut generics = fn_generics(f, outer, &mut io.syms, known);
    let declared = generics.len();
    let FnHeads {
        rest_traits,
        hidden,
    } = fn_heads(scope, io, (&names, &named), f, &mut generics);
    let written = written_params(io, f);
    let self_name = outer_self.is_some().then(|| io.syms.intern("Self"));
    let self_word = io.syms.intern("self");
    let (binders, fresh) = result::fresh_doms(io, f, &fname);
    let (rows, seen) = Default::default();
    let mut top_ranges = (io.doms, Vec::new());
    let mut cx = TyCx {
        axes: None,
        names: &tyconv::Offering(&named, || tyconv::Scope::every(&*names)),
        env: scope.tables,
        syms: &io.syms,
        item: item.clone(),
        generics: &generics,
        outer: &generics,
        args: None,
        expanding: Vec::new(),
        doms: tyconv::Doms::of(&doms),
        scoped: &tyconv::unscoped,
        self_ty: outer_self.clone(),
        self_name,
        rows: Some(&rows),
        ret_slots: None,
        next_set: Some(outer_sets),
        top_ranges: Some(&mut top_ranges),
        any_range: None,
        seen: Some(&seen),
    };
    let mut errors = Vec::new();
    let mut self_mode = SelfMode::None;
    let mut self_owned = false;
    let mut self_name = self_word;
    let mut self_ty = None;
    let mut params = Vec::new();
    let mut param_syms = Vec::new();
    let jag = shapes::jagged(&cx, f, written);
    let sig_takes_self = sig.as_ref().is_some_and(|s| s.self_mode != SelfMode::None);
    for (k, p) in f.params.iter().enumerate() {
        if p.is_self || (k == 0 && sig_takes_self) {
            self_name = p.name;
            self_owned = p.owned;
            self_mode = trait_impl::receiver_mode(p, sig.as_ref());
            // A free fn's `self` says what it extends (R08.1.4).
            self_ty = match (&outer_self, &p.ty) {
                (Some(t), _) => Some(t.clone()),
                (None, Some(t)) => Some(conv_form(&mut cx, t, &mut errors)),
                (None, None) => {
                    errors.push(Msg::at(
                        item.at(p.name_span),
                        Msg::verdict(
                            cpl_diag::codes::UNKNOWN_TYPE,
                            "`self` of a free fn needs a type",
                        ),
                    ));
                    None
                }
            };
            continue;
        }
        let from_trait = (sig.as_ref()).and_then(|s| s.params.get(params.len()).cloned());
        let jagged = jag.get(k).cloned().flatten();
        let ty = match (&p.ty, from_trait, &jagged) {
            // `k: 0..=n`: the range its ends reach over the earlier parameters' (R06.4.1).
            (_, _, Some(((lo, hi), written))) => {
                shapes::reach(&mut cx, written, Ty::Range(*lo, *hi), &mut errors)
            }
            (Some(t), tr, None) => {
                let w = shapes::param_ty(&mut cx, t, &mut errors);
                let what = || format!("`{fname}`'s parameter `{}`", io.syms.text(p.name));
                restate::ty(
                    w,
                    tr.as_ref(),
                    outer_sets,
                    item.at(p.name_span),
                    &what,
                    &mut errors,
                )
            }
            (None, Some(t), None) => {
                let what = format!("`{fname}`'s parameter `{}`", io.syms.text(p.name));
                trait_impl::left_to_trait(t, declared, item.at(p.name_span), &what, &mut errors)
            }
            (None, None, None) => {
                let m = trait_impl::untyped(item.at(p.name_span), io.syms.text(p.name));
                tyconv::said_ty(&item, &mut errors, m)
            }
        };
        param_syms.push(p.name);
        params.push(Param {
            name: io.syms.text(p.name).to_string(),
            label: io.syms.text(p.label).to_string(),
            ty,
            mutable: p.mutable,
            owned: p.owned || shapes::opt_mut(&p.ty),
            named_only: p.named_only,
            variadic: p.variadic,
            default: refs(&item, p.default.clone()),
            written: refs(&item, jagged.map(|j| j.1).or_else(|| spelled(&p.ty))),
            opt_mut: shapes::opt_mut(&p.ty),
        });
    }
    let n_sets = sig
        .as_ref()
        .map_or(cx.next_set.unwrap_or(0), |s| outer_sets + s.sets);
    // A fn type in a result is "whatever this fn returns": filled in after the body is checked.
    cx.next_set = None;
    cx.ret_slots = Some(0);
    let mut ret_doms = doms.clone();
    ret_doms.extend(fresh);
    cx.doms = tyconv::Doms::of(&ret_doms);
    let receiver = (self_mode != SelfMode::None).then_some(self_name);
    let lent = result::receiver_lent(f);
    let (ret, region, lends) =
        match result::of(&mut cx, f, receiver, &param_syms, &item, &mut errors) {
            Some(r) => {
                let what = || format!("`{fname}`'s result");
                let tr = sig.as_ref().map(|s| &s.ret);
                let ret = restate::ty(r.ret, tr, outer_sets, item.at(f.span), &what, &mut errors);
                (ret, r.region, r.lends)
            }
            None => {
                let lent = lent.or_else(|| sig.as_ref().and_then(|s| s.lends.clone()));
                let ret = sig.as_ref().map_or(Ty::Unit, |s| {
                    let (at, what) = (item.at(f.span), format!("`{fname}`'s result"));
                    trait_impl::left_to_trait(s.ret.clone(), declared, at, &what, &mut errors)
                });
                (ret, None, lent)
            }
        };
    let n_ret_sets = sig
        .as_ref()
        .map_or(cx.ret_slots.unwrap_or(0), |s| s.ret_sets);
    let (mut bounds, mut implied, field_bounds) =
        bounds::stated(&mut cx, scope, f, &generics, &hidden, &mut errors);
    let out = (&mut bounds, &mut implied);
    bounds::row_bounds(scope, rows.take(), &rest_traits, &generics, &hidden, out);
    // A decorator changes meaning, so one the slice does not implement refuses the program; it is
    // never skipped.
    let kind = DeclKind::Fn {
        params: f.params.len(),
    };
    let attr_at = |x: &forms::AttrForm| {
        use cpl_syntax::ast::AstNode;
        item.at(x.node.as_ref().map_or(f.span, |n| n.syntax().span()))
    };
    for x in &f.attrs {
        // `@memo` spells its table: the word names which, never picked for it (R06.4.1).
        let bare = x
            .node
            .as_ref()
            .and_then(|n| n.args())
            .is_none_or(|a| a.args().next().is_none());
        if x.attr == Decorator::Memo && bare {
            let msg = Msg::verdict(
                cpl_diag::codes::BAD_MEMO,
                "`@memo` spells its table: write `@memo(array)` or `@memo(map)`",
            );
            errors.push(Msg::at(attr_at(x), msg));
            continue;
        }
        attr_rules::check(x, kind, &item, &mut errors);
        if x.attr == Decorator::Lint {
            let body = f.body.written_expr().map(|e| {
                use cpl_syntax::ast::AstNode;
                let toks = e.syntax().tokens().filter(|t| !t.kind().is_trivia());
                toks.map(|t| (t.kind(), t.text().to_string())).collect()
            });
            let receiver = (self_mode != SelfMode::None).then_some(self_name);
            let lint_params = (receiver.into_iter().chain(param_syms.iter().copied()))
                .map(|p| io.syms.text(p).to_string())
                .collect();
            let lf = attr_rules::LintedFn {
                name: &fname,
                params: lint_params,
                yields: f.yields,
                body,
            };
            attr_rules::lint(x, &lf, &item, &mut errors);
        }
        if !attr_rules::built(x.attr) {
            let name = x.attr.name().to_string();
            errors.push(Msg::at(attr_at(x), Unbuilt::Decorator { name }));
        }
    }
    let has = |a: Decorator| f.attrs.iter().any(|x| x.attr == a);
    // A getter is read like a field, so nothing but `self` may need an argument (R02.6.6).
    let getter = has(Decorator::Get);
    let words = |a: Decorator| decorated::words(&f.attrs, a);
    let missing_defaults = getter && params.iter().any(|p| p.default.is_none());
    let marks = fn_marks(
        &mut io.syms,
        (f, &item),
        (owner, self_mode),
        missing_defaults,
        &binders,
        &mut errors,
    );
    let receiver = self_ty.as_ref().filter(|_| self_mode != SelfMode::None);
    let built = intrinsic(f, &item, &fname, receiver, &params, &ret);
    let intrinsic = built.known;
    let on_destructure = result::on_destructure(&item, f, &ret, &region, &mut errors);
    let (next_dom, top_ranges) = top_ranges;
    io.doms = next_dom;
    let at = io.fns;
    let body = f.body.kind();
    let decl = FnDecl {
        type_names: seen.take(),
        made: (0, 0),
        holes_from: io.reserve_doms(domains::hole_slots(&ret)),
        at,
        name: fname.clone(),
        owner,
        self_mode,
        self_owned,
        self_name: io.syms.text(self_name).to_string(),
        self_ty,
        value_params: value_params::positions(&f.value_params, &generics),
        generics,
        owner_generics: outer.len(),
        bounds,
        field_bounds,
        implied,
        params,
        labels: (f.params.iter())
            .filter(|p| p.named_only)
            .map(|p| io.syms.text(p.label).to_string())
            .collect(),
        ret,
        n_sets,
        n_ret_sets,
        region,
        lends,
        uses: f
            .uses
            .iter()
            .map(|n| io.syms.text(*n).to_string())
            .collect(),
        body,
        intrinsic,
        fast: words(Decorator::Fast).into_iter().next(),
        getter,
        droppable: has(Decorator::Droppable),
        public: f.public,
        same_keys: has(Decorator::SameKeys),
        aka: words(Decorator::Aka),
        aka_args: decorated::aka_args(&f.attrs),
        was: words(Decorator::Was),
        on_destructure,
        span: item.at(f.span),
        item,
        module: m,
        shape: Default::default(),
    };
    // A method marked `@test` is no test: `cpl test` runs free fns only.
    let out = FnOut {
        id: fid,
        decl,
        rejected: built.rejected,
        misdeclared: built.misdeclared,
        errors,
        marks,
        test: owner.is_none() && has(Decorator::Test),
        interactor: owner.is_none() && has(Decorator::Interactor),
        checker: owner.is_none() && has(Decorator::Check),
        top_ranges,
    };
    io.fns += 1;
    out
}

impl TyForm {
    /// The type as written, for a form read from syntax.
    pub fn written(&self) -> Option<&cpl_syntax::ast::Type> {
        match self {
            TyForm::Written(t) => Some(t),
            TyForm::Param(_)
            | TyForm::SelfTy
            | TyForm::SelfAssoc(_)
            | TyForm::Named(..)
            | TyForm::Tuple(_)
            | TyForm::Record(_)
            | TyForm::Default(_)
            | TyForm::Unread(_) => None,
        }
    }
}

impl BodyForm {
    /// The expression a written `= e` body is.
    pub fn written_expr(&self) -> Option<&cpl_syntax::ast::Expr> {
        match self {
            BodyForm::Written(Some(cpl_syntax::ast::FnBody::Expr(e))) => Some(e),
            BodyForm::Written(_) | BodyForm::Value(_) | BodyForm::Synth(_) | BodyForm::None => None,
        }
    }
}

fn written_params(io: &ItemOut, f: &forms::FnForm) -> Vec<(String, Option<cpl_syntax::ast::Type>)> {
    f.params
        .iter()
        .map(|p| {
            let t = p.ty.as_ref().and_then(TyForm::written).cloned();
            (io.syms.text(p.name).to_string(), t)
        })
        .collect()
}
