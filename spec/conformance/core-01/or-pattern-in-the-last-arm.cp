// expect: ok, output "3 9\n0 8"
// rule: 01.7.3
enum Either = A(v: Int) | B(v: Int)
fn get(e: Either) -> Int = match e:
    A(x) | B(x) => x
fn first(a: Int, b: Int) -> Int = match (a, b):
    (x, _) | (_, x) if x > 5 => x
    _ => 0
print(get(Either.A(3)), get(Either.B(9)))
print(first(2, 7), first(8, 1))
