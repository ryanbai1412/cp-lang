//! What ownership reads of the declarations, each answer by id (db.md `own::Cx`): own
//! holds no declaration table and does not depend on decls; the driver answers these.
use cpl_base::sym::Sym;
use cpl_ty::roles::Role;
use cpl_ty::ty::{FnId, StructId, Ty};
use std::collections::BTreeSet;

pub trait Cx: cpl_ir::order::Keys {
    /// The parameters, receiver first, whose values fn `f`'s result borrows (R05.6.1).
    fn lends(&self, f: FnId) -> BTreeSet<usize>;
    /// Each parameter's declared type of fn `f`, receiver first.
    fn param_tys(&self, f: FnId) -> Vec<Ty>;
    /// The type parameters of fn `f` that are plain in its body: bound `Copy`, or a domain's
    /// positions (R05.2.4).
    fn copy_params(&self, f: FnId) -> BTreeSet<usize>;
    /// The type parameters `t` puts where a struct needs a domain (`[V]Int`): plain too.
    fn domains_in(&self, t: &Ty, out: &mut BTreeSet<usize>);
    /// How fn `f` takes each parameter, receiver first: read, `mut` or `var` (R05.2.3).
    fn modes(&self, f: FnId) -> Vec<cpl_ir::ir::Mode>;
    /// How trait `tr`'s method `m` takes each parameter, receiver first; empty if it has none.
    fn trait_modes(&self, tr: cpl_ty::ty::TraitId, m: Sym) -> Vec<cpl_ir::ir::Mode>;
    /// Trait `tr`'s declaration of method `m`, whose signature every impl's follows.
    fn trait_method(&self, tr: cpl_ty::ty::TraitId, m: Sym) -> Option<FnId>;
    /// Whether fn `f`'s signature writes `lends`.
    fn declares_lends(&self, f: FnId) -> bool;
    /// Whether generator `f`'s item is steered by the loop: written in place for one turn,
    /// never moved (R06.3.4).
    fn steers(&self, f: FnId) -> bool;
    /// Whether fn `f` is an `s[k]` read: a call of it lends only the cell at key `k` (R12.4.5).
    fn reads_key(&self, f: FnId) -> bool;
    /// An index view's cells live in its source, even when the descriptor is a local.
    fn index_view(&self, s: StructId) -> bool;
    /// Whether the source of a search is indexed (R07.9.11).
    fn indexed(&self, ty: &Ty) -> bool;
    /// Whether fn `f` takes a receiver.
    fn has_receiver(&self, f: FnId) -> bool;
    /// The struct fn `f` is a method of, when it is one.
    fn method_of(&self, f: FnId) -> Option<StructId>;
    /// Where fn `f`'s variadic parameter sits, receiver counted.
    fn variadic(&self, f: FnId) -> Option<usize>;
    /// Whether fn `f` has no body (a trait's required method).
    fn bodiless(&self, f: FnId) -> bool;
    /// Whether fn `f` is a generator (`yields T`), whose frame ends with its walk.
    fn generator(&self, f: FnId) -> bool;
    /// Whether fn `f` makes a literal the program wrote: `@role(str_literal)` or a method of
    /// the `@literal("[]")` trait's impls (R07.5.10).
    fn literal_maker(&self, f: FnId) -> bool;
    /// Struct `s`'s fields, in order.
    fn fields(&self, s: StructId) -> &[(Sym, Ty)];
    /// The payload structs of enum `s`'s variants, each over `s`'s type parameters.
    fn payloads(&self, s: StructId) -> Vec<StructId>;
    /// Which of struct `s`'s fields are `@cache` fields (R05.10.9).
    fn cached(&self, s: StructId) -> &[bool];
    /// The text a name was written with, for messages.
    fn text(&self, s: Sym) -> &str;
    /// The struct filling role `r`.
    fn role_struct(&self, r: Role) -> Option<StructId>;
    /// The fn filling role `r`.
    fn role_fn(&self, r: Role) -> Option<FnId>;
}
