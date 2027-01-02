// Change n + 1 to n + n, then check the fix.
let n: 1..=8 = read()
print(n + 1)

@alt(program)
fn brute():
    let n: Int = read()
    print(n + n)
