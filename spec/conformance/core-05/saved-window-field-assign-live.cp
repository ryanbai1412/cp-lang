// expect: E0602
// rule: 05.5.3 05.7.6
struct Pair<T>(id: Int, var value: T)
struct Outer<T>(var pair: Pair<T>)
fn keep(replace: Bool):
    var a = [1, 2, 3]
    var b = [5, 6, 7]
    var saved = Outer(Pair(42, b[..2]))
    if replace:
        for w in a.windows(2):
            saved.pair.value = w
    a.push(4) // <- here
    print(saved.pair.id, saved.pair.value.last!)
keep(true)
