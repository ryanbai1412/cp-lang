// expect: ok, output "8 703 10"
// rule: R06.4.12 R02.4.4
// A declared operator taking the optional itself wins over reading its payload.
struct Box(v: Int)
@coerce
fn unbox(b: Box) -> Int = b.v
struct Total(n: Int)
impl Add for Total:
    fn add(a, b) = Total(a.n + b.n)
impl Add<?Box> for Total:
    fn add(a, b) = Total(a.n + 100 * (b?.v ?? 0))
let x: ?Box = Box(7)
let y: ?Total = Total(7)
print((x + 1) ?? 0, (Total(3) + x).n, (Total(3) + y)!.n)
