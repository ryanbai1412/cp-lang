// expect: ok, output "5"
// rule: trace.4
// tool: run --release
// input: "4 5"
// Discard logging in submissions while preserving evaluation of the arguments.
debug(1, 2, read<Int>())
print(read<Int>())
