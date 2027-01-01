struct P:
    x: Int
    fn origin() -> P:
        P(0)
enum Dir:
    Up
    Down
fn g() -> Int:
    let p = P.‸1
    let d = Dir.‸2
    let l = List<Int>.‸3
    0
// expect 1: origin, read
// expect 2: Down, Up, adjacent, contains, contiguous, end ...
// expect 3: default, filled, new, read, with_room
// expect-diags: E0103@111..111, E0103@128..128, E0103@151..151
