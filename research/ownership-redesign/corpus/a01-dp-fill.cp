// expect: ok
// idiom: A1
let n = 10
var dp = [0 for _ in 0..n]
dp[1] = 1
for i in 2..n: dp[i] = dp[i - 1] + dp[i - 2]
print(dp[n - 1])
