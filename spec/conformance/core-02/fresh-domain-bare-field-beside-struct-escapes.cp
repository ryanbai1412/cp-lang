// expect: E0313
// has: "fresh domain `P` cannot escape"
// rule: 02.9.2
// A struct in a returned record packs its domain, but a bare `[P]` field beside it still escapes.
struct S<V, P>:
    at: [P]V
fn mk<V: Clone>(r: V, k: Int) -> (s: S<V, _>, xs: _): // <- here
    domain P = 0..k
    (s: S([P] _ => r.clone()), xs: [P] p => p.ord)
