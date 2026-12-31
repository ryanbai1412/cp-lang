// expect: E0302
// rule: 04.3.4
// A `var` list's length can change between two spellings of one range, so each is its own axis.
var xs = [1, 2, 3]
var dp: [0..=xs.len, 0..2]Int = [0..=xs.len, 0..2] (_, _) => 0
xs.push(4)
let next: [0..=xs.len, 0..2]Int = [0..=xs.len, 0..2] (i, _) => i
dp = next // <- here
print(dp[1, 0])
