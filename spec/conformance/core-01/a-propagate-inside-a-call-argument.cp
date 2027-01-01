// expect: ok, output "2 0 1"
// rule: 01.8.6 02.4.7
// The argument propagates None through the call. Only a present value reaches keep.
var calls = 0
fn keep(x: Int) -> Int:
    calls += 1
    x
fn f(xs: List<Int>) -> ?Int = keep(xs.max()?)
let present = f([1, 2])
let absent = f([])
print(present ?? 0, absent ?? 0, calls)
