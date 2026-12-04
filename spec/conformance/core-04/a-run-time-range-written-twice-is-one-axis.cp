// expect: ok, output "2"
// input: "3\n"
// rule: 04.2.25
// Two spellings of one range over one binding are one type: `dp = next` swaps tables over `0..=n`.
let n: 1..=10 = read()
var dp: [0..=n]Int = [0..=n] _ => 0
let next: [0..=n]Int = [0..=n] i => 2 * i
dp = next
print(dp[1])
