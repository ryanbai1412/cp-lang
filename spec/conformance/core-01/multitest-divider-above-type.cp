// expect: ok, output "6\n1"
// rule: 01.7.5
// input: "2\n3\n4\n"
// `@!multitest` heading a constant-modulus `type` divides the file at the next line that runs.
@!multitest
type Z = Mod<7>
let n = Z(read<Int>())
print(n * Z(2))
