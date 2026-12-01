// expect: ok, output "4"
// rule: 05.10.2
// The lambda is made at `xs`'s last use and only reads it, so `xs` moves in; the list holding the lambda can be returned (decision 759).
fn makers() -> List<() -> Int>:
    let xs = [4]
    [() => xs[0]]
print(makers()[0]())
