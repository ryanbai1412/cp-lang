// expect: R0001
// rule: 13.1.1 09.4.3 01.5.2
// input: "64\n"
// `unchecked` drops `<<`'s overflow check, not its trap on an amount outside 0..64, so a shift that is a statement still traps, at its own line (decision 732).
let k = read<Int>()
unchecked:
    1 << k // <- here
print("ok")
