// expect: ok, output "17"
// input: "1 16"
// rule: 10.2.3
// The input ends in a token, with no line end after it: the read that waits for more and finds
// the end still reads the whole token.
let a: Int = read()
let b: Int = read()
print(a + b)
