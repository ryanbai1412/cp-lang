// expect: ok, output "0 1\n1 0"
// input: "5\n"
// rule: R06.4.12
// An entry read as its value is loaded: over a range with run-time ends it compares as an `Int`,
// so a bound outside the range is just false, and a nested fn reading it needs no capture.
let n = read<2..=50>()
let xs: List<1..=n> = [1, 2]
print(if xs.max()! > 100: 1 else: 0, if 100 > xs.max()!: 1 else: 0)
fn split():
    fn high() -> Bool = xs.max()! > 1
    fn low() -> Bool = xs.find(y => y > 0)! > 1
    print(if high(): 1 else: 0, if low(): 1 else: 0)
split()
