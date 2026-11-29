// expect: R0001
// rule: 13.1.1 09.4.3 01.5.8
// input: "-1\n"
// `unchecked` drops `**`'s overflow check, not its negative-power trap, so a power whose value is dropped still traps, at its own line (decision 732).
let k = read<Int>()
unchecked:
    let _ = 2 ** k // <- here
print("ok")
