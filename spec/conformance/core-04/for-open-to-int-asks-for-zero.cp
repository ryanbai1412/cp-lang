// expect: E0302
// rule: 04.4.30
// has: "`..n` over `Int` has no first value: write `0..n`"
// `for k in ..3` over plain `Int` has no first value to start from, so it asks for `0..3`
// (decision 812); `..3` where positions or a value query's bounds are wanted is unchanged.
for k in ..3: print(k) // <- here
