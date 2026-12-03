fn add(a: Int, b: Int, by: Int = 1) -> Int = a + b * by
struct P(x: Int)
impl P:
    fn moved(self, dx: Int, dy: Int) -> P:
        P(self.x + dx + dy)
fn g(p: P) -> Int:
    let a = add(‸1)
    let b = add(1, ‸2)
    let c = add(1, 2, by: ‸3)
    let d = p.moved(1, ‸4).x
    let e = add(add(1, ‸5), 2)
    let f = add(1, 2, 3, ‸6)
    let h = nope(1, ‸7)
    let i = add(1,‸8
    0
// expect 1: fn add(a: Int, b: Int, by: Int = 1) -> Int @ a: Int
// expect 2: fn add(a: Int, b: Int, by: Int = 1) -> Int @ b: Int
// expect 3: fn add(a: Int, b: Int, by: Int = 1) -> Int @ by: Int = 1
// expect 4: fn moved(self, dx: Int, dy: Int) -> P @ dy: Int
// expect 5: fn add(a: Int, b: Int, by: Int = 1) -> Int @ b: Int
// expect 6: fn add(a: Int, b: Int, by: Int = 1) -> Int @ by: Int = 1
// expect 7: nothing
// expect 8: fn add(a: Int, b: Int, by: Int = 1) -> Int @ b: Int
// expect-diags: E0303@183..188, E0303@201..209, E0201@232..235, E0303@250..262, E0303@281..289, E0201@333..337, E0101@358..359
