//! How an item's signature is built over the other items' answers, read by key, without
//! writing the scope's tables (items.md 7(n)).
use super::bounds::RestTrait;
use super::forms::{AttrForm, BodyForm, FnForm, TyForm};
use super::hidden::Hidden;
use super::{
    attr_rules, collect, Decls, FnFacts, FnId, Named, Owner, Param, SelfMode, TraitId, View,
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
        self.absorb_marks(id, at, out.marks, &mut out.errors);
        super::shapes::add_shapes(self, id);
        let span = || self.fns[id].span.clone();
        if out.test {
            self.test_fns.push((id, span()));
        }
        if out.interactor {
            self.interactor_fns.push((id, span()));
        }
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
        }
    }
    /// Runs builder step `f` over these tables read-only, joining the names it interns into
    /// them after (items.md 7(n)).
    pub(super) fn with_added<R>(&mut self, f: impl FnOnce(SigCx, &mut Added) -> R) -> R {
        let mut added = Added::over(&self.syms);
        let r = f(self.cx(), &mut added);
        let new = added.into_added();
        self.syms.join(&new);
        r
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

/// A fn's bound heads with the traits its `..rest` parameters' records take (R06.1.5), its
/// read-only `[K]T` templates (R07.5.11) and the hidden parameters (R08.4.1) they add.
pub(super) struct FnHeads {
    pub rest_traits: Vec<RestTrait>,
    pub tpls: Vec<(usize, usize, Sym)>,
    pub hidden: Hidden,
}

/// Fn form `f`'s [`FnHeads`], each parameter they add pushed to `generics`; `named` is what a
/// name means in its module `names`.
pub(super) fn fn_heads(
    cx: SigCx,
    io: &mut ItemOut,
    (names, named): (&View, &dyn Fn(Sym) -> Option<Named>),
    f: &FnForm,
    from_sig: bool,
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
    let tpls = super::indexed::params(cx, syms, f, from_sig, generics, &mut heads);
    let hidden = super::hidden::hidden_params(cx, syms, &heads, generics);
    FnHeads {
        rest_traits,
        tpls,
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
    use cpl_syntax::literal::{string_parts, StrPart};
    let mut built = BuiltIntrinsic {
        known: None,
        misdeclared: Vec::new(),
        rejected: false,
    };
    let BodyForm::Written(Some(FnBody::Expr(Expr::Intrinsic(e)))) = &f.body else {
        return built;
    };
    let tok = e.id();
    let text = tok.as_ref().map_or("", |t| t.text());
    let n: String = (string_parts(text).into_iter())
        .filter_map(|p| match p {
            StrPart::Text(s) => Some(&text[s.start as usize..s.end as usize]),
            StrPart::Expr(_) => None,
        })
        .collect();
    let at = item.at(e.syntax().span());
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
    pub top_ranges: Vec<super::TopRange>,
}
