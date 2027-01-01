// expect: ok, output "3 8"
// rule: 05.10.6 08.2.5
fn run():
    fn id<T>(x: T) -> T = x
    let f = id<Int>
    print(f(3), id<Int>(8))
run()
