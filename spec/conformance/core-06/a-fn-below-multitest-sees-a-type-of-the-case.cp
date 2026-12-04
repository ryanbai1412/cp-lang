// expect: ok, output "4\n1"
// rule: 06.1.7
// input: "2\n5\n3\n"
// A fn below `@!multitest` is in the per-test body, so it sees a type the case declares (R01.9.1).
@!multitest
let m: 2..=100 = read()
type Z = Mod(m)

fn double(x: Int) -> Z:
    var t: Z = 0
    t += Z(x) + Z(x)
    t

print(double(2))
