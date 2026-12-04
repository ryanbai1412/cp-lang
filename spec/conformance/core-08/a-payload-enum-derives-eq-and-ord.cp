// expect: ok, output "1 0 0 1\n1 0 1 1 0\n1"
// rule: 08.1.6
// An enum with payloads derives `Eq` and `Ord` from its fields: variants in declaration order,
// then the payload field by field.
fn b(x: Bool) -> Int = if x: 1 else: 0
enum N:
    A(x: Int, y: Int)
    B(s: Str)
    C
print(b(N.A(1, 2) == N.A(1, 2)), b(N.A(1, 2) == N.A(1, 3)), b(N.A(1, 2) == N.C), b(N.C == N.C))
print(b(N.A(1, 2) < N.A(1, 3)), b(N.A(2, 0) < N.A(1, 9)), b(N.A(9, 9) < N.B("a")), b(N.B("a") < N.B("b")), b(N.C < N.A(0, 0)))
var xs = [N.C, N.B("z"), N.A(3, 1), N.B("a"), N.A(1, 5)]
xs.sort()
print(b(xs == [N.A(1, 5), N.A(3, 1), N.B("a"), N.B("z"), N.C]))
