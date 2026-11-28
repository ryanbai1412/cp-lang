// expect: ok, output "1 4 2 3"
// engines: next
// An `else:` whose last line is an inline `if c: a else: b` gives the `if`'s value (R01.2.4).
fn f(back: Bool, p: Int) -> Int:
    let s = if back:
        if p > 0: 1 else: 2
    else:
        if p < 3: 3 else: 4
    if s < 0: return -1
    s
print(f(true, 1), f(false, 5), f(true, 0), f(false, 1))
