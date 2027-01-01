// expect: ok, output "1 5 5 4 0 0"
// input: "5 7 11\n"
// rule: 01.8.8
var calls = 0
fn bound() -> Int:
    calls += 1
    read<Int>()

let one_based = [i for i in 1..=bound()]
let lo: 1..=10 = read()
let hi: lo..=2048 = read()
let closed = [i for i in lo..=hi]
let open = [i for i in lo..hi]
let reversed = [i for i in hi..lo]
// Computing the width of this empty interval would overflow.
let extreme = [i for i in 9223372036854775807..-2]
print(calls, one_based.len, closed.len, open.len, reversed.len, extreme.len)
