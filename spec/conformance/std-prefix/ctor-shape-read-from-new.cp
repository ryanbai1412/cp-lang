// expect: ok, output "6"
// R02.11.4 selects the first declaration for a bare name and uses explicit arity otherwise.
struct Tally<D, T>:
    n: Int
    fn new(a: [D]T) -> Tally<D, T> = Tally<D, T>(1)
struct Tally<T>:
    n: Int
    fn new(a: List<T>) -> Tally<T> = Tally<T>(a.len * 2)
let t: Tally<Int> = Tally<Int>([1, 2, 3])
let first = Tally([1, 2, 3])
assert first.n == 1
print(t.n)
