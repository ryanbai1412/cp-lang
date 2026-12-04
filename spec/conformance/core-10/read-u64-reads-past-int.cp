// expect: ok, output "18446744073709551615 7"
// rule: 10.2.6
// input: "18446744073709551615 +007\n"
// A `U64` reads the whole 64-bit range, past `Int`, and takes a `+` and leading zeros.
let (a, b): (U64, U64) = read()
print(a, b)
