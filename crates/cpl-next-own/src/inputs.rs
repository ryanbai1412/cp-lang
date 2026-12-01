//! What ownership reads of the declarations, each answer by id (design/v2 `OwnInputs`): own
//! holds no declaration table and does not depend on decls; the driver answers these.
use cpl_next_base::sym::Sym;
use cpl_next_ty::roles::Role;
use cpl_next_ty::ty::{FnId, StructId, Ty};
use std::collections::BTreeSet;

pub trait OwnInputs: cpl_next_ir::order::Keys {
    /// The parameters, receiver first, whose values fn `f`'s result borrows (R05.6.1).
    fn lends(&self, f: FnId) -> BTreeSet<usize>;
    /// The type parameters each parameter's declared type of fn `f` names, receiver first.
    fn param_params(&self, f: FnId) -> Vec<BTreeSet<usize>>;
    /// Whether fn `f`'s signature writes `lends`.
    fn declares_lends(&self, f: FnId) -> bool;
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
    /// The type parameters of fn `f` its signature bounds `Copy`: plain in its body (R05.2.4).
    fn copy_params(&self, f: FnId) -> BTreeSet<usize>;
    /// The struct filling role `r`.
    fn role_struct(&self, r: Role) -> Option<StructId>;
}
