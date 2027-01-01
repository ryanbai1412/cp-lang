// expect: ok, output "13 20 43 13"
// rule: 06.4.1
let n = 4
@memo(array)
fn score(i: 1..=n, j: 0..n) -> Int = i * 10 + j
print(score(1, 3), score(2, 0), score(4, 3), score(1, 3))
