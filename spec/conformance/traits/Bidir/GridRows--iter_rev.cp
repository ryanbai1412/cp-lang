// expect: ok, output "12 3"
// engines: next
domain R = 0..2
domain C = 0..3
let g: [R, C]Int = [R, C] (r, c) => Int(r) * 3 + Int(c)
fn back<S: Bidir<T>, T: Seq<Int>>(s: S) -> List<Int> = [x.sum() for x in s.iter_rev()]
print(back(g.rows))
