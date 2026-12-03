// A call building a struct shows each way to build it: its `new`s beside its conversion,
// whichever the arguments so far pick (signature.md §1). `D.m(x)` converts `x` to
// a member of `D`, so it shows that member's struct.
domain Town = 0..5
fn f() -> Int:
    let a = Str(‸1)
    let b = Town.cuts(‸2)
    0
// expect 1: pub fn new() -> Str @ no parameter, pub struct Str @ no parameter
// expect 2: pub struct Cut<D: Domain> @ no parameter
// expect-diags: E0303@292..303
