// expect: ok, output "made\n23"
// rule: 06.1.8
struct Offset(n: Int)
fn add(self: Offset, x: Int) -> Int = self.n + x
fn make() -> Offset:
    print("made")
    Offset(10)
fn apply(f: (Int) -> Int) -> Int = f(1) + f(2)
print(apply(make().add))
