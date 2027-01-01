// expect: ok, output "12 11 2"
// rule: 05.4.3 05.10.6
// A nested fn's `mut` parameter is the caller's place, as a top-level fn's is: `bump` writes
// the list's cells and its own capture, and `swap` exchanges two cells through two places.
fn go() -> Str:
    var a = [1, 2]
    var t = 0
    fn bump(mut x: Int):
        t += 1
        x += 10
    bump(mut a[0])
    bump(mut a[1])
    fn swap(mut p: Int, mut q: Int):
        (p, q) = (q, p)
    swap(mut a[0], mut a[1])
    "{a} {t}"
print(go())
