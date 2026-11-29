// expect: R0202
// rule: 01.5.2
// I128's lowest value `/ -1` is 2^127, past `I128`, so it traps; its `% -1` is 0.
let lowest = I128(-1) << 127
print(lowest / I128(-1)) // <- here
