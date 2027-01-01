// expect: E0005
// rule: 08.2.9
// An `if const` test must be known at compile time: a value read from the input is not.
let verbose = read<Int>() > 0
if const verbose: // <- here
    print("x")
