// expect: E0302
// rule: 04.3.4
// A `var` can change between two spellings of one range, so each is an axis of its own.
var n = 3
var dp: [0..=n]Int = [0..=n] _ => 0
n = 4
let next: [0..=n]Int = [0..=n] i => 2 * i
dp = next // <- here
print(dp[1])
