// expect: ok, output "2\n3"
// rule: 05.5.3 05.7.6
// The caller needs the return layout of the copy that reads this window.
struct Saved(value: Slice<List<Int>>)
fn save(w: Slice<List<Int>>) -> lends Saved:
    Saved(w)
var a = [1, 2, 3]
for w in a.windows(2):
    let saved = save(w)
    print(saved.value.last!)
