// expect: R0502 (checked)
// rule: 10.2.6
// input: "+99999999999999999999\n"
// has: "`+99999999999999999999` does not fit in an `Int`"
// A `+` token past `Int` is out of the contract as an unsigned or `-` one is (decision 736).
let x = read<Int>() // <- here
print(x)
