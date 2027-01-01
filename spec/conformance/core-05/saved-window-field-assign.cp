// expect: ok, output "6 10\n3 17"
// rule: 05.5.3 05.7.6
// The two assignments change different parts of the same type argument.
struct Pair<A, B>(var left: A, var right: B)
struct Outer<T>(var pair: T)
fn keep(replace: Bool):
    var a = [1, 2, 3]
    var b = [5, 6, 7]
    var c = [9, 10, 11]
    var d = [15, 16, 17]
    var saved = Outer(Pair(b[..2], c[..2]))
    if replace:
        for w in a.windows(2):
            saved.pair.left = w
        for w in d.windows(2):
            saved.pair.right = w
    print(saved.pair.left.last!, saved.pair.right.last!)
    a.push(4)
    d.push(18)
keep(false)
keep(true)
