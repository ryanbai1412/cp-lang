// expect: ok, output "3 1 1 2 1 2"
// rule: 05.2.2
// An enum whose variants carry payloads clones field by field like a struct: a list of them
// concatenates, and `h.clone()` of a variant holding a list leaves `h` usable.
domain F = 0..3
enum Link:
    Flight(f: F)
    Hold(xs: List<Int>)
    Gone
fn items(l: Link) -> List<Int> = match l:
    Hold(xs) => xs.clone()
    _ => []
let ls = [Flight(F(1)), Gone] + [Hold([1])]
let h = Hold([1, 2])
let c = h.clone()
let k = match ls[0]:
    Flight(f) => Int(f)
    _ => 0
print(ls.len, k, items(c), items(h))
