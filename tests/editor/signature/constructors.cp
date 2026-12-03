struct P(x: Int, y: Int = 0)
struct Box<T>(item: T, n: Int)
struct Counter:
    var seen: Int

    /// Starts at `from`.
    fn new(from: Int, step: Int) -> Counter = Counter(from + step)
enum Shape:
    Circle(r: Int)
    Rect(w: Int, h: Int)
fn f() -> Int:
    let a = P(1, ‸1)
    let b = P(y: ‸2)
    let c = Box(‸3)
    let d = Counter(1, ‸4)
    let e = Rect(1, ‸5)
    let g = P(1, 2, ‸6
    0
// expect 1: struct P(x: Int, y: Int = 0) @ y: Int = 0
// expect 2: struct P(x: Int, y: Int = 0) @ y: Int = 0
// expect 3: struct Box<T>(item: T, n: Int) @ item: T
// expect 4: fn new(from: Int, step: Int) -> Counter @ step: Int
// expect 5: Shape.Rect(w: Int, h: Int) @ h: Int
// expect 6: struct P(x: Int, y: Int = 0) @ y: Int = 0
// expect-diags: E0303@290..296, E0201@292..294, E0303@309..314, E0303@327..339, E0303@352..361, E0101@375..376
