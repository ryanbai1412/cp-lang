// expect: ok, output "5"
// rule: R02.6
// A constant declared inside a struct body.
struct K:
    x: Int
    const BASE = 5
    fn base(self) -> Int = K.BASE
print(K(0).base())
