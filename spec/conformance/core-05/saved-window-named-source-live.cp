// expect: E0602
// rule: 05.5.3 05.7.6
// A name between construction and storage preserves the same view.
struct Pair(id: Int, var value: Slice<List<Int>>)
fn show(p: Pair):
    print(p.id, p.value.last!)
fn keep(replace: Bool):
    var a = [1, 2, 3]
    var b = [5, 6, 7]
    let first = b[..2]
    let initial = first
    var saved = Pair(42, initial)
    if replace:
        for w in a.windows(2):
            saved.value = w
    b.push(8) // <- here
    show(saved)
    a.push(4)
keep(false)
keep(true)
