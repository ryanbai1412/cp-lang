// expect: E0603
// rule: 05.10.2
struct View(f: Int -> Int)
fn make() -> View:
    let t = [1, 2]
    View(d => t[d]) // <- here
