// expect: ok, output "small 3\nbig"
// rule: 08.2.9
// An `if const` test is any compile-time `Bool`, a comparison of consts included, and the
// form used as a value takes the branch the test picks.
const N = 3
const LIMIT = 10
if const N < LIMIT:
    print("small", N)
else:
    print("big")
let word = if const N * 4 > LIMIT: "big" else: "small"
print(word)
