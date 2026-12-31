// expect: ok, output "4\n9\n1 2\n2"
// rule: R06.4.12
// An entry put where a list's element or a lambda's result is still to infer reads as its value
// (decision 814). A lambda a `return` gives an entry keeps it at each result, and a list of
// entries is written by its type.
let a = [5, 9, 2, 9]
let lo = [a.min()!, 2]
print(lo[0] + lo[1])
let f = () => a.max()!
let y: Int = f()
print(y)
let k = (c: Bool) =>
    if c: return a.max()!
    a.min()!
print(k(true).key, k(false).key)
let es: List<Entry<Int, Int>> = [a.min()!]
print(es[0].key)
