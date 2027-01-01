// expect: ok, output "4"
// rule: trace.4
// tool: run
// has: "[line "
// has: "x = 3"
// has: "x == 3 = true"
// has: "x < 0 = false"
// `debug(x)` prints the expression and its value with its line, apart from the program's output; `build` drops it (bundle.2).
let x = 3
debug(x)
if debug(x == 3) and not debug(x < 0): print(x + 1)
