// expect: ok, output "0 2 4 0 2"
// engines: next
// A generator prints what one walk yields (R10.3.1).
fn evens(n: Int) -> yields Int:
    for i in 0..n: yield 2 * i
print(evens(3), "{evens(2)}")
