// expect: ok, output "-8\n-6338253001141147007483516026880\n0\n-170141183460469231731687303715884105728"
// rule: 01.5.10
// `x << k` is `x * 2 ** k`, a negative `x` included; I128's lowest value `% -1` is 0 (R01.5.2).
let x = -1
print(x << 3)
let m = I128(-5)
print(m << 100)
let lowest = I128(-1) << 127
print(lowest % I128(-1))
print(lowest)
