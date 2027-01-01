//! A name a hole offers, and how completion ranks it (editor/features/complete.md §1a).
use crate::check::TypeFit;
use crate::foreign::Foreign;
use crate::index::Shown;
use std::sync::Arc;

/// A name a hole offers (editor/features/complete.md §1a).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub name: String,
    pub kind: OfferKind,
    pub shown: Option<Arc<Shown>>,
    /// A module-level name declared in the file being edited: it ranks before a library's.
    /// Members rank by kind alone.
    pub own: bool,
    /// How a member is written, which ranks members; every other name is `Called`.
    pub standing: Standing,
    /// Only for calls after a dot: can the argument list be empty?
    pub call_empty: Option<bool>,
    /// How a member's type meets the type its place wants; every other name is `Open`.
    pub fit: TypeFit,
    /// What other libraries call it, for a std item `spec/lib/inventory.md` lists: typing
    /// `lower_bound` offers `first_ge`.
    pub foreign: &'static [Foreign],
}

impl Offer {
    /// A module-level name, which ranks by `own` alone.
    pub(crate) fn top(
        name: String,
        kind: OfferKind,
        shown: Option<Arc<Shown>>,
        own: bool,
    ) -> Offer {
        let (standing, fit) = (Standing::Called, TypeFit::Open);
        Offer {
            foreign: crate::foreign::of_top(&name, kind, own),
            name,
            kind,
            shown,
            own,
            standing,
            call_empty: None,
            fit,
        }
    }
}

/// How a member is written, in the order completion ranks members.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Standing {
    /// A variant or const a type's name offers: `Dir.Up`, `P.ORIGIN`.
    Named,
    /// Read like a field: a field, or a getter (`xs.len`).
    Read,
    /// A method also spelled with a word, such as `x in s`. Keep it near the getters.
    WordOperator(String),
    /// Called by name: a method of the receiver's own type or of a trait it has.
    Called,
    /// A library method every receiver meeting its bounds has (`self: S` with `S: Seq<T>`).
    General,
    /// One most types have and code rarely names: an `@operator` trait's (`eq` is `==`), a
    /// `@derive` trait's (`clone`), or a blanket impl's (`read_as`).
    Common,
}

/// What a hole's offer names: a member after `recv.`, or a module-level name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfferKind {
    Field,
    Method,
    Fn,
    Const,
    Struct,
    Enum,
    /// An enum's variant named bare (R02.7.1).
    Variant,
    /// A top-level `domain` line's name (R02.9).
    Domain,
    Trait,
    /// `type Cell = (Int, Int)` (R02.6.2).
    Alias,
    /// A core type, `Int` (contract 9's `Prim`).
    Prim,
    /// A `context` (R09.1): read as a value, `io.answers`.
    Context,
}

impl OfferKind {
    /// What a bare name in an expression may name.
    pub fn is_value(self) -> bool {
        !matches!(self, Self::Trait | Self::Alias | Self::Prim)
    }

    /// Whether a bare name of this kind is a whole value, with no `(` or `.` after it: a fn, a
    /// const, a variant or a context, and a domain, whose name as a value is its whole range
    /// (R04.2.21). A type's name is a value only called (R02.6.3, R07.8.1) or as a path's head.
    pub fn is_bare_value(self) -> bool {
        use OfferKind::*;
        match self {
            Field | Method | Fn | Const | Variant | Context | Domain => true,
            Struct | Enum | Alias | Prim | Trait => false,
        }
    }

    /// What a written type may name.
    pub fn is_type(self) -> bool {
        use OfferKind::*;
        matches!(self, Struct | Enum | Domain | Alias | Prim)
    }
}
