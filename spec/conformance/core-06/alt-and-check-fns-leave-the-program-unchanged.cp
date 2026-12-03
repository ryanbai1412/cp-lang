// expect: ok, output "6"
// input: "3\n"
// rule: 06.4.3
// `@alt` and `@check` are tool roles: a plain run never calls them, and the program runs as
// if they were ordinary fns.
let n: 1..=5 = read()
fn sum_to(k: Int) -> Int = k * (k + 1) / 2

@alt(sum_to)
fn slow_sum_to(k: Int) -> Int = (1..=k).sum()

@alt(program)
fn slow():
    let m: 1..=5 = read()
    print((1..=m).sum())

@check
fn right() -> Bool:
    let m: 1..=5 = read()
    sum_to(m) == slow_sum_to(m)

print(sum_to(n))
