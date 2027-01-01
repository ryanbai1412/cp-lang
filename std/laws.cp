//! The values `cpl stress` tries a law's arguments with. Each argument is tried with every value
//! its type's `samples()` lists, so a law over a type of your own runs once it says its samples.
//!
//! start: `Sample`, `Sample.samples`, `samples_of`
//! example: `Bool.samples() == [false, true]`

/// A type `cpl stress` tries a law's argument with: a short fixed list holding the values a law
/// most often breaks at (zero, one, signs, the ends).
///
/// example: `fn values<T: Sample>() -> List<T> = T.samples(); values<Bool>() == [false, true]`
pub trait Sample:
    /// The values an argument of this type is tried with, in the order they are tried.
    ///
    /// cost: linear in the number of samples for primitive types
    /// example: `Bool.samples().len == 2`
    fn samples() -> List<Self>

/// Small values of each sign, a power of two, and the common modulus and its negation.
impl Sample for Int:
    fn samples() -> List<Int> = [0, 1, -1, 2, -2, 3, 5, -7, 10, 64, 1000, 1000000007, -1000000007]

impl Sample for Bool:
    fn samples() -> List<Bool> = [false, true]

impl Sample for F64:
    fn samples() -> List<F64> = [0.0, 1.0, -1.0, 0.5, 2.0, -3.25, 1000.0]

impl Sample for Char:
    fn samples() -> List<Char> = ['a', 'b', 'z', 'A', '0', ' ']

impl Sample for Str:
    fn samples() -> List<Str> = ["", "a", "b", "ab", "ba", "abc"]

/// A range type of at most 64 values is walked whole. A longer one gives its two first and two
/// last values and `Int`'s samples inside it, in order.
impl Sample for _..=_:
    fn samples() -> List<Self>:
        var out = List<Self>()
        if Self.count <= 64:
            for k in 0..Self.count: out.push(Self.nth(k))
            return out
        for k in [0, 1, Self.count - 2, Self.count - 1]: out.push(Self.nth(k))
        for x in Int.samples():
            if let p = Self.at(x): out.push(p)
        out.sort()
        out.dedup()
        out

/// Every position of a domain, in its walk: an enum's variants, a declared domain's places.
impl<D: Domain> Sample for D:
    fn samples() -> List<D>:
        var out = List<D>()
        for k in 0..D.count: out.push(D.nth(k))
        out

/// `T.samples()` for a type written as an argument: what `cpl stress` walks `x: T` with.
///
/// cost: one call to `T.samples()`
/// example: `samples_of<Bool>() == [false, true]`
pub fn samples_of<T: Sample>() -> List<T> = T.samples()

/// What a type with `law`s has: each law by name, the pool size each of its parameters draws
/// from, and whether it holds at given picks. A struct declaring a `law` gets it derived, its
/// samples one `List` when every law parameter has one type, else a record of a list per type
/// keyed by the type's name (R08.3.5).
///
/// example: `let f = (a: Int, b: Int) => a + b; laws_hold(f, [0, 1, 2])`
@role(lawful)
pub trait Lawful<S>:
    /// Each law, in declaration order.
    ///
    /// cost: depends on the implementation, one law for a binary function
    /// example: `let f = (a: Int, b: Int) => a + b; f.laws[0].name == "assoc"`
    @get fn laws(self) -> lends List<(
        name: Str,
        sizes: S -> List<Int>,
        holds: (S, List<Int>) -> Bool,
    )>

/// A bare `(T, T) -> T` promises associativity, the law every fold of it needs, so
/// `laws_hold(-, xs)` is false (R08.3.3).
impl<T: Eq> Lawful<List<T>> for (T, T) -> T:
    @get fn laws(self) -> lends List<(
        name: Str,
        sizes: List<T> -> List<Int>,
        holds: (List<T>, List<Int>) -> Bool,
    )>:
        let op = self
        let sizes = (xs: List<T>) => [xs.len, xs.len, xs.len]
        let holds = (xs: List<T>, k: List<Int>) => (
            op(op(xs[k[0]], xs[k[1]]), xs[k[2]]) == op(xs[k[0]], op(xs[k[1]], xs[k[2]]))
        )
        [(name: "assoc", sizes: sizes, holds: holds)]

/// Whether every law of `x` holds at every choice of its arguments from `samples` (R08.3.3).
///
/// cost: up to one check per combination of samples for each law
/// example: `let f = (a: Int, b: Int) => a - b; not laws_hold(f, [0, 1])`
pub fn laws_hold<X: Lawful<S>, S>(x: X, samples: S) -> Bool:
    for l in x.laws:
        if not law_holds(l, samples): return false
    true

/// Whether law `l` holds at every choice of its arguments from `samples`.
fn law_holds<S>(
    l: (name: Str, sizes: S -> List<Int>, holds: (S, List<Int>) -> Bool),
    samples: S,
) -> Bool:
    let sizes = l.sizes(samples)
    var picks: List<Int> = []
    var more = true
    for n in sizes:
        picks.push(0)
        if n == 0: more = false
    while more:
        if not l.holds(samples, picks): return false
        more = false
        var k = 0
        while k < sizes.len and not more:
            picks[k] += 1
            if picks[k] < sizes[k]:
                more = true
            else:
                picks[k] = 0
                k += 1
    true

/// The check a stress run gives each value it makes of a type with laws: every law holds at
/// each choice of its arguments from their type's `samples()`, else it fails naming the law
/// (R08.3.3).
///
/// cost: up to one check per combination of the samples for each law
/// example: `let f = (a: Int, b: Int) => a + b; sample_laws(f)(1, 2) == 3`
@role(law_sample)
pub fn sample_laws<X: Lawful<List<T>>, T: Sample>(x: X) -> X:
    let samples = T.samples()
    for l in x.laws:
        assert law_holds(l, samples), "law {l.name} does not hold"
    x
