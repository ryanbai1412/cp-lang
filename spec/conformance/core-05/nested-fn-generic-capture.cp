// expect: ok, output "5 1 2"
// rule: 05.10.6
fn run<A>(a: A):
    var calls = 0
    fn second<T>(first: A, x: T) -> T:
        calls += 1
        x
    let i = second(a, 5)
    let b = second(a, true)
    print(i, if b: 1 else: 0, calls)
run(4)
