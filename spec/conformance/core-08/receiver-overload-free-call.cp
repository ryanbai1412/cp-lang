// expect: ok, output "2 1 3 2"
// rule: 08.1.4 06.1.6
fn score(self: Range<Int>) -> Int = 2
fn score<D>(self: Range<D>) -> Int = 1
fn score<D>(self: Range<D>, bonus: Int) -> Int = bonus
domain V = 0..4
print(score(1..4), score(V(0)..V(2)), (1..4).score(3), (1..4).score())
