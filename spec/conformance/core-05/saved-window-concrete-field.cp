// expect: ok, output "42 6\n42 3"
// rule: 05.5.3 05.7.6
// A concrete field has no type parameter to carry its borrowed layout.
struct Pair(id: Int, var value: Slice<List<Int>>)
fn show(p: Pair):
    print(p.id, p.value.last!)
fn keep(replace: Bool):
    var a = [1, 2, 3]
    var b = [5, 6, 7]
    var saved = Pair(42, b[..2])
    if replace:
        for w in a.windows(2):
            saved.value = w
    show(saved)
    a.push(4)
keep(false)
keep(true)
