// expect: ok, output "7"
// rule: 05.10.16
// A closure that is not `move` lends the heap local it captures rather than owning it, so
// binding it to a second name copies it and both stay usable.
fn go() -> Int:
    let xs = [4, 5]
    let h = (k: Int) => k + xs.len
    let h2 = h
    h(1) + h2(2)
print(go())
