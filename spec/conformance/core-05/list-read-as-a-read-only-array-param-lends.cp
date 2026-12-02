// expect: ok, output "2\n2"
// rule: 05.3.1 04.4.22
// A list passed to a read-only `[E]T` parameter is lent, so it is still there after the call.
fn f<E>(xs: [E]Int) -> Int = E.count
let a = [1, 2]
print(f(a))
print(f(a))
