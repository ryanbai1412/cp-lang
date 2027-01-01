// expect: ok, output "3 3 1"
// rule: 05.7.3 07.6.2
// The walk runs after the lambda that evaluated its receiver returned.
domain D = 0..3
var cells: [D]Bitset<D> = Bitset<D>.new()
cells[1] = Bitset<D>.single(D(2))
let sums = D.flat_map(a => cells[a].each().map(c => Int(a) + Int(c)))
print(sums.sum(), sums.sum(), cells[1].count)
