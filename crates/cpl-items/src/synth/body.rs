//! [`SynthBody`]: the shapes a made fn's body takes.
use crate::sym::Sym;

/// A made fn's body, by variant, with no syntax in between: each is one shape the language
/// derives or desugars, and check types it into the fn's body through ordinary resolution, from
/// one per-field typed expansion. Std's bodies over `fields(a)` replace these and reuse that
/// expansion.
#[derive(Clone, Debug, PartialEq)]
pub enum SynthBody {
    /// `a.x == b.x and ..` over the compared fields, through the `==` operator's trait (R08.1.6).
    EqFields(Vec<Sym>),
    /// `a.x < b.x or (a.x == b.x and ..)`, lexicographic in declaration order (R08.1.6).
    LtFields(Vec<Sym>),
    /// `S(x: a.x.m(), ..)`: a `@derive` trait's one method on each field, `clone` among them
    /// (R08.1.6, R05.2.2).
    EachField { method: Sym, fields: Vec<Sym> },
    /// `S(x: p.m<F>(), ..)`: a `@derive` method making a `Self` from its first parameter, each
    /// field read at its own type, as `Read`'s `read(mut input)` (R10.2.1).
    MadeEach { method: Sym, fields: Vec<Sym> },
    /// `S(x: F.m(), ..)`: a `@derive` method with no parameter making a `Self`, each field made
    /// by its own type's, in declaration order, as `Random`'s `gen()` (R06.4.3).
    MadeStatic { method: Sym, fields: Vec<Sym> },
    /// `Pack(a.x, Pack(a.y, ())).m(rest..)`: a `@derive_fields` method on the fields packed into
    /// the `@role(pack)` struct, read from `Roles` (R08.1.6).
    PackFields { method: Sym, fields: Vec<Sym> },
    /// `match a: E.V(x, ..) => E.V(x.m(), ..)`: a `@derive` trait's one method on each payload
    /// field of the variant `a` is, `clone` among them; per variant, its field names (R05.2.2).
    VariantEach {
        method: Sym,
        variants: Vec<Vec<Sym>>,
    },
    /// Per variant its field names: `a`'s and `b`'s tags equal and the variant's fields equal, or
    /// with `lt`, `a`'s tag first or equal tags and its fields lexicographically less (R08.1.6).
    VariantCmp { lt: bool, variants: Vec<Vec<Sym>> },
    /// A `@derive_parts` method on an enum: per variant its field names; that method on
    /// `Pack(tag, Pack(x, ..))`, the tag and the payload packed (R08.1.6).
    VariantPack {
        method: Sym,
        variants: Vec<Vec<Sym>>,
    },
    /// An enum read by its tags: the variant `p.variant([tags])` picks, its payload read field by
    /// field (R10.2.1).
    VariantByTag {
        method: Sym,
        variants: Vec<(Sym, String, usize)>,
    },
    /// A `@derive_fields` method on an enum: that method on the variant's token (R10.3.5).
    VariantName {
        method: Sym,
        variants: Vec<(Sym, String)>,
    },
    /// `@get fn name(self) = self.name`: a bodiless `@get` member met by the field of its name
    /// (R12.11.3, R08.1.7).
    Getter(Sym),
    /// `fn name(self) = self`: a trait's `= self` default, in an impl whose `Self` is the
    /// member's type (decision 714).
    SelfValue,
    /// Call an implementation with every optional parameter omitted.
    WithDefaults(crate::ty::FnId),
    /// A `without` form's member on a record it fits: `fn R(self, to: P0) = (to: to, w: self.w)`,
    /// its added fields from its parameters, then the kept ones from `self` (R08.4.1).
    Without { added: Vec<Sym>, kept: Vec<Sym> },
    /// A record of domains as the product domain, row-major with the last field fastest
    /// (R04.2.10): its size, `A.count * B.count * ..`, through the `@role(positions)` trait's
    /// count member.
    ProductCount { count: Sym, n: usize },
    /// Position `k` of the product: field `i` is `A_i.nth(k / (the sizes after it) % its size)`.
    ProductNth {
        nth: Sym,
        count: Sym,
        fields: Vec<Sym>,
    },
    /// The rank of a position: `((self.a.ord * B.count) + self.b.ord) * ..`.
    ProductOrd {
        ord: Sym,
        count: Sym,
        fields: Vec<Sym>,
    },
    /// `Int(e)` and a payload-free enum's rank as a domain: the variant's position in
    /// declaration order (R02.7, R04.2.22).
    EnumToInt(Vec<Sym>),
    /// `E(x)` and the enum's `nth(k)`: `x` checked through the `@role(variant_check)` fn to be
    /// in `0..n`, then the variant at that position (R02.7, R04.2.22).
    IntToEnum { check: Sym, variants: Vec<Sym> },
    /// A payload-free enum's size as a domain: its number of variants (R04.2.22).
    EnumCount(usize),
    /// A struct's derived `laws` (R08.3.5): per law, its name and the pool each parameter draws
    /// from, `keys` naming each pool's field of a record of samples, or none for one list.
    Laws {
        laws: Vec<(Sym, Vec<usize>)>,
        keys: Vec<Sym>,
        /// The trait whose laws they are, by its module and name, or none for the struct's own.
        of: Option<(crate::decls::ModId, Sym)>,
    },
}
