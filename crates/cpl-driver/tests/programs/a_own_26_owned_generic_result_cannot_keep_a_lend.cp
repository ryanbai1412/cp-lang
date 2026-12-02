// expect: E0603
// rule: R05.5.1, R05.5.3
// An owned `List<T>` result can't hold `xs[0]`, which is lent from the read parameter `xs`:
// the body clones it or the signature says `lends` (decision 763).
fn heads<T>(xs: List<T>) -> List<T>:
    var out: List<T> = []
    out.push(xs[0])
    out // <- here
print(heads(["a"]).len)
