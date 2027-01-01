//! What link reads beyond the bodies, each answer by key.
use cpl_base::ids::SourceId;
use cpl_base::sym::Sym;
use cpl_ir::ir::{Func, FuncKey};
use cpl_ir::ops::Intrinsic;
use cpl_ir::whole::GlobalId;
use cpl_ty::ty::{AddedId, DomId, FnId, FnRef, ImplIdx, SetAdds, SetTy, StructId, TraitId, Ty};

/// The impl one trait's call takes at one type: which impl, and the type arguments its head binds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    pub imp: ImplIdx,
    pub binds: Vec<Ty>,
}

/// An impl's head as link fits it to a type: its parameter count, the type it is for, and the
/// arguments it gives the trait.
pub struct ImplHead<'a> {
    pub n_generics: usize,
    pub for_: &'a Ty,
    pub trait_args: &'a [Ty],
}

/// What link reads of the declarations, each answer by id (design/v2 `LinkInputs`): link holds no
/// declaration table and does not depend on decls; the driver answers these.
pub trait LinkInputs: cpl_ir::order::Keys {
    /// Fn `f`'s name, for messages.
    fn fn_name(&self, f: FnId) -> &str;
    /// Types `ts` as a log field shows them: the language's syntax, items by path.
    fn shown(&self, ts: &[Ty]) -> String;
    /// Where fn `f` is declared.
    fn fn_span(&self, f: FnId) -> SourceId;
    /// The trait fn `f` is declared in, when it is a trait's fn.
    fn trait_of(&self, f: FnId) -> Option<TraitId>;
    /// How many type parameters fn `f` has.
    fn n_generics(&self, f: FnId) -> usize;
    /// The type of fn `f`'s first parameter.
    fn first_param(&self, f: FnId) -> Option<&Ty>;
    /// Each parameter's declared type of fn `f`, receiver first.
    fn param_tys(&self, f: FnId) -> Vec<Ty>;
    /// Fn `f`'s bounds: each type parameter with the trait and arguments it must meet.
    fn bounds(&self, f: FnId) -> Vec<(usize, TraitId, Vec<Ty>)>;
    /// Whether fn `f` takes a context (`uses`).
    fn has_uses(&self, f: FnId) -> bool;
    /// The operation fn `f` is, when it is an intrinsic.
    fn intrinsic(&self, f: FnId) -> Option<Intrinsic>;
    /// The type fn `f` is a method of.
    fn self_ty(&self, f: FnId) -> Option<&Ty>;
    /// Whether fn `f` has no body (a trait's required method).
    fn bodiless(&self, f: FnId) -> bool;
    /// How many set parameters fn `f` has, and how many its result passes on.
    fn n_sets(&self, f: FnId) -> usize;
    fn n_ret_sets(&self, f: FnId) -> usize;
    /// Fn `f`'s declared result type.
    fn ret(&self, f: FnId) -> &Ty;
    /// Whether fn `f` is in the user's program, not a library (entry rule, Rtrace.2).
    fn of_program(&self, f: FnId) -> bool;
    /// Number of declared arguments, before any field layouts added by ownership.
    fn struct_arity(&self, s: StructId) -> usize;
    /// The payload structs of sum `s`'s variants, in order.
    fn payloads(&self, s: StructId) -> Vec<StructId>;
    /// The field of record `s` named `name`; none when `s` is no record.
    fn record_field(&self, s: StructId, name: Sym) -> Option<usize>;
    /// Trait `tr`'s fn named `name`.
    fn trait_method(&self, tr: TraitId, name: Sym) -> Option<FnId>;
    /// The method name and the number of trait arguments following `Self` in a call of `f`.
    fn method_slot(&self, tr: TraitId, f: FnId) -> Option<(Sym, usize)>;
    /// Whether `tr` is a row trait, which a record meets by its fields (R08.4.1).
    fn row_trait(&self, tr: TraitId) -> bool;
    /// For row trait `tr`'s update `method`, `with(u)`: the field `u` is of record `s`, and how
    /// many fields `s` has.
    fn row_update(&self, s: StructId, tr: TraitId, method: Sym) -> Option<(usize, usize)>;
    /// How many of `n` arguments to `tr` are inputs, not associated types.
    fn n_inputs(&self, tr: TraitId, n: usize) -> usize;
    /// The text a name was written with, for messages.
    fn text(&self, s: Sym) -> &str;
    /// Makes domain `d`'s rows visible to `impl_for`, as a body declaring it is reached (S11).
    fn add_dom(&self, d: &DomId);
    /// Item `item`'s `k`th fn, in the order its domains' keys count them (`FnAt`).
    fn item_fn(&self, item: &cpl_base::ids::ItemId, k: usize) -> Option<FnId>;
    /// The impl of `tr` at `args` that `t` takes, by the checker's one choice (R08.1.2).
    fn impl_for(&self, tr: TraitId, args: &[Ty], t: &Ty) -> Option<Chosen>;
    fn impl_head(&self, imp: ImplIdx) -> ImplHead<'_>;
    /// Impl `imp`'s fn named `name`, and whether it is another trait's default that runs with
    /// the receiver as its `Self` (a domain row's `Random.gen`).
    fn impl_method(&self, imp: ImplIdx, name: Sym) -> Option<(FnId, bool)>;
    /// Whether record type `t` meets row trait `tr` at `args` by its fields.
    fn row_holds(&self, t: &Ty, tr: TraitId, args: &[Ty]) -> bool;
}

/// `generic(ItemId)`: one fn's generic IR.
pub trait Generics {
    fn generic(&self, key: &FuncKey) -> Option<&Func<Ty>>;
}

/// What the checker's set adds say: what a fn's body adds to its `slot`-th set parameter, what
/// the top level puts in a global's sets, and the call a `SetTy::AddedAt` names.
pub trait Summaries {
    fn adds(&self, f: FnId, slot: usize) -> Option<SetTy>;
    fn global_set(&self, g: GlobalId, k: usize) -> Option<SetTy>;
    fn added_at(&self, c: AddedId) -> Option<(FnRef, usize)>;
}

impl Summaries for SetAdds {
    fn adds(&self, f: FnId, slot: usize) -> Option<SetTy> {
        self.params.get(&(f, slot)).cloned()
    }
    fn global_set(&self, g: GlobalId, k: usize) -> Option<SetTy> {
        self.globals.get(&(g.0, k)).cloned()
    }
    fn added_at(&self, c: AddedId) -> Option<(FnRef, usize)> {
        self.calls.get(&c).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoFns;
    impl Generics for NoFns {
        fn generic(&self, _: &FuncKey) -> Option<&Func<Ty>> {
            None
        }
    }

    #[test]
    fn a_generics_view_answers_by_key() {
        let g: &dyn Generics = &NoFns;
        assert!(g.generic(&FuncKey::Main).is_none());
    }
}
