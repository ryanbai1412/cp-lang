// expect: ok, output "3\n3"
// rule: 05.5.3 05.7.6
// T has different parameter positions in the caller and the reader.
struct Pair<T>(id: T, var value: Slice<List<Int>>)
fn show<T>(p: Pair<T>):
    print(p.value.last!)
fn keep<U,T>(other: U, id: T):
    var a = [1, 2, 3]
    var b = [5, 6, 7]
    var saved = Pair(id, b[..2])
    for w in a.windows(2):
        saved.value = w
    show(saved)
keep([2], 1)
keep(1, [2, 3])
