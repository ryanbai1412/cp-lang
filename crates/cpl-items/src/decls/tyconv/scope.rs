//! What a type written in a body is read in.

use super::*;

impl<'a> TyCx<'a> {
    /// Start a conversion at the written item's scope. Callers that allocate
    /// set parameters or record source bindings supply their own cursors.
    pub(in crate::decls) fn new(
        item: &ItemId,
        generics: &'a [Sym],
        names: &'a dyn Scope,
        env: &'a dyn TypeTables,
        syms: &'a dyn crate::sym::SymLookup,
        doms: Doms<'a>,
    ) -> Self {
        Self {
            names,
            env,
            syms,
            item: item.clone(),
            generics,
            outer: generics,
            args: None,
            expanding: Vec::new(),
            doms,
            scoped: &unscoped,
            self_ty: None,
            self_name: None,
            rows: None,
            ret_slots: None,
            drawn: false,
            next_set: None,
            field_sets: Default::default(),
            axes: None,
            top_ranges: None,
            any_range: None,
            seen: None,
        }
    }
}

/// What a type written in a body is read against: its module's names, the body's type
/// parameters, and the domains it has in scope.
pub struct BodyScope<'a> {
    pub tables: &'a dyn TypeTables,
    pub names: &'a dyn Names,
    pub syms: &'a dyn crate::sym::SymLookup,
    pub m: ModId,
    pub generics: &'a [Sym],
    pub doms: Doms<'a>,
    pub scoped: &'a dyn Fn(&str) -> Option<Ty>,
    /// The item the body is in, where a constant type argument it writes is found.
    pub item: ItemId,
    /// Whether to record where a name a type writes names a struct or a domain, for the editor.
    pub seen: bool,
    /// Whether the type is drawn, `gen<T>`'s: a type argument it leaves out is a hole.
    pub drawn: bool,
}

impl BodyScope<'_> {
    pub(super) fn run<R>(&self, f: impl FnOnce(&mut TyCx, &mut Vec<Msg>) -> R) -> (R, Vec<Msg>) {
        self.run_at(None, f)
    }
    pub(super) fn run_at<R>(
        &self,
        axes: Option<&Axes>,
        f: impl FnOnce(&mut TyCx, &mut Vec<Msg>) -> R,
    ) -> (R, Vec<Msg>) {
        self.run_seen(axes, f).0
    }
    /// [`Self::run_at`], with what the names the type writes name when `seen` asks for them.
    pub(super) fn run_seen<R>(
        &self,
        axes: Option<&Axes>,
        f: impl FnOnce(&mut TyCx, &mut Vec<Msg>) -> R,
    ) -> ((R, Vec<Msg>), TypeNames) {
        let seen = std::cell::RefCell::new(Vec::new());
        let mut errors = Vec::new();
        let names = super::Offering(
            |n: Sym| self.names.named(self.m, n),
            || self.names.names(self.m),
        );
        let mut cx = TyCx {
            axes,
            scoped: self.scoped,
            drawn: self.drawn,
            seen: self.seen.then_some(&seen),
            ..TyCx::new(
                &self.item,
                self.generics,
                &names,
                self.tables,
                self.syms,
                self.doms,
            )
        };
        let r = f(&mut cx, &mut errors);
        ((r, errors), seen.take())
    }
}

/// Where a type names a struct, a domain, an alias or a core type, item-relative, for the editor.
pub type TypeNames = Vec<(cpl_base::ids::NodeId, TypeName)>;

/// What a name written in a type names, for the editor.
#[derive(Clone, Debug, PartialEq)]
pub enum TypeName {
    Struct(StructId),
    Domain(cpl_ty::ty::DomId),
    /// `Z` of `type Z = Mod(p)`, `E` of `domain E = (u: V, v: V)`: a type the program's top
    /// level makes, by the statement making it.
    Made(ItemId),
    /// `W` of a fn's own `type W = Mod(p)` or product domain: a type a body makes, by that type.
    Body(Ty),
    Alias(AliasId),
    /// `Int`, `Bool`, `Raw`: a type no item declares.
    Core(crate::decls::CoreType),
    /// `u` of `(u: V, v: V)`: field `.1` of that record struct.
    Field(StructId, usize),
    /// `P1` of `Mod<P1>` or `0..P1`: a const as a type argument or range end.
    Const(ConstId),
    /// `n` of `0..=n`: a top-level value as a range end.
    Top(cpl_ty::ty::TopValueId),
    /// `T` of `x: T`: the `.0`th type parameter of the item converting it.
    Generic(usize),
}

/// Records that `name`, written in a type, names value `v`.
pub(super) fn see_value(cx: &TyCx, name: &SyntaxToken, v: TypeName) {
    if let Some(seen) = cx.seen {
        seen.borrow_mut().extend(name.id().map(|id| (id, v)));
    }
}

/// Records each label of record type `fields` as the field of record struct `d` it names: `d`
/// is keyed by its field names in order, so a label's place is its field's, known before `d`'s
/// row is filled.
pub(super) fn see_fields(cx: &TyCx, d: StructId, fields: &[next::RecordTypeField]) {
    let Some(seen) = cx.seen else {
        return;
    };
    for (i, n) in (fields.iter().enumerate()).filter_map(|(i, f)| Some((i, f.name()?))) {
        seen.borrow_mut()
            .extend(n.id().map(|id| (id, TypeName::Field(d, i))));
    }
}

/// Records what the last of `segs` names, when `n` names an alias, a domain, a core type or a
/// struct here,
/// in the order `named` looks, and `cx` records.
pub(super) fn see(cx: &TyCx, segs: &[SyntaxToken], n: Sym) {
    let (Some(seen), Some(last)) = (cx.seen, segs.last()) else {
        return;
    };
    if let Some(i) = cx.generics.iter().position(|g| *g == n) {
        seen.borrow_mut()
            .extend(last.id().map(|id| (id, TypeName::Generic(i))));
        return;
    }
    if cx.self_name == Some(n) {
        return;
    }
    let named = cx.names.named(n);
    let found = if let Some(Ty::Dom(i)) = cx.doms.get(&n) {
        TypeName::Domain(i.clone())
    } else if let Some(item) = made(cx, n) {
        TypeName::Made(item)
    } else if let Some(t) = body_made(cx, n) {
        TypeName::Body(t)
    } else if let Some(Named::Alias(a)) = named {
        TypeName::Alias(a)
    } else if let Some(c) = cx.env.core_type(n) {
        TypeName::Core(c)
    } else if let Some(Named::Struct(s)) = named {
        TypeName::Struct(s)
    } else {
        return;
    };
    seen.borrow_mut().extend(last.id().map(|id| (id, found)));
}

/// The statement making the top level's type `n`, when `n` names it here and no body's own type
/// hides it.
fn made(cx: &TyCx, n: Sym) -> Option<ItemId> {
    let (item, t) = cx.env.top_type(n)?;
    (cx.doms.get(&n) == Some(&t)).then_some(item)
}

/// The type a body makes as `n`, `type W = Mod(p)`'s or a product domain's, when `n` names it.
fn body_made(cx: &TyCx, n: Sym) -> Option<Ty> {
    let t = (cx.doms.own.get(&n).cloned()).or_else(|| (cx.scoped)(cx.syms.text(n)))?;
    matches!(t, Ty::Struct(..)).then_some(t)
}

/// Records what each name the program's aliases from `from` on write in their types names,
/// read once where each is declared: a use of one expands it unrecorded.
pub(in crate::decls) fn see_aliases(
    d: &mut Decls,
    from: usize,
) -> std::collections::BTreeSet<AliasId> {
    let mut graph = std::collections::BTreeMap::new();
    let mut seen_names = Vec::new();
    for id in d.aliases.ids().skip(from) {
        let decl = d.alias(id);
        let doms = d.cx().scope.doms(decl.module);
        graph.insert(
            id,
            crate::cycles::alias_edges(d, &d.syms, id, |n| doms.contains_key(&n)),
        );
        if !decl.program {
            continue;
        }
        let names = |n: Sym| decl.names.get(&n).copied();
        let seen = std::cell::RefCell::new(Vec::new());
        let mut cx = TyCx {
            expanding: vec![id],
            next_set: Some(0),
            seen: Some(&seen),
            ..TyCx::new(
                &decl.at.item,
                &decl.generics,
                &names,
                &*d,
                &d.syms,
                Doms::of(&doms),
            )
        };
        // What is wrong in it is said at its uses, and as E0323 for a cycle.
        if let Some(ty) = d
            .node(&decl.ty)
            .and_then(<cpl_syntax::ast::Type as cpl_syntax::ast::AstNode>::cast)
        {
            conv(&mut cx, &ty, &mut Vec::new());
        }
        let names = (decl.module, decl.at.item.clone(), seen.take());
        seen_names.push(names);
    }
    d.item_type_names.extend(seen_names);
    crate::cycles::alias_cycles(&graph)
}
