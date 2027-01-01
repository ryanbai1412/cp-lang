// expect: E0603
// rule: 05.6.1 05.7.8
// The initial copy lives in this frame even when the alternative borrows a parameter.
struct Saved(var value: Slice<List<Int>>)
fn keep(a: List<Int>, replace: Bool) -> lends Saved:
    var b = [5, 6, 7]
    let first = b[..2].clone()
    var saved = Saved(first)
    if replace:
        for w in a.windows(2):
            saved.value = w
    saved // <- here
let a = [1, 2, 3]
print(keep(a, false).value.last!)
