//! Why a bound is owed (R08.1.2): what `oblige` settles and names when it is not met.
use cpl_ty::ty::FnId;

/// Why a type must meet a trait, which names the verdict when it does not.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Origin {
    /// A bound a fn or impl states; `Stated(f, i)` is fn `f`'s on its type parameter `i`, at a call.
    Bound,
    Stated(FnId, usize),
    /// What a bound's trait says of an associated type it hides: met by a parameter as stated,
    /// asked of any other type only to fix its hidden arguments (`FnDecl::implied`).
    Implied,
    /// `T(x)`: `x` is converted by its impl of the `@role(convert)` trait (R04.2.28).
    Convert,
    /// `T(x)` where `T`'s `new` takes nothing: without a conversion, `x` is one argument too
    /// many (R02.6.3, R07.8.1).
    Construct,
    /// `where fields(T): Tr` at a call: met field by field by the struct `T` is there, or by
    /// the caller's own field-wise bound on its parameter (R08.2.13, decision 756).
    Fields,
}
