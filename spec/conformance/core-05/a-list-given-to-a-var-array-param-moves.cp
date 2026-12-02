// expect: ok, output "3"
// rule: 05.3.1
// A list given to a `var [Int]T` parameter moves into it, so a struct built from it owns it
// and returning that struct borrows nothing of the caller.
struct W(a: [Int]Int)
fn mk(var a: [Int]Int) -> W = W(a)
fn build() -> W:
    let xs: List<Int> = [3, 1, 2]
    mk(xs)
print(build().a.len)
