// expect: ok, output "5"
// rule: 05.10.6 06.1.7
fn run() -> Int:
    let i = id(5)
    fn id<T>(x: T) -> T = x
    i
print(run())
