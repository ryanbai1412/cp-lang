struct P(x: Int, yx: Int, Xs: Int)
impl P:
    fn norm(self) -> Int:
        self.x
fn use_it(p: P) -> Int:
    let a = p.‸1
    p.X‸2
// expect-not 1: adjacent
// `ahead` and `back` should not fit a plain struct: std's `ahead<D>` lacks a `Domain` bound.
// expect 1: Xs, x, yx, ahead, back, clone ...
// expect 2: Xs, x, yx
// expect-diags: E0103@122..122, E0203@127..130
