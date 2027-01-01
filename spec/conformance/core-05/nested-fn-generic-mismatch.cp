// expect: E0302
// rule: 05.10.6 08.2.5
fn run():
    fn id<T>(x: T) -> T = x
    let x = id<Bool>(8) // <- here
run()
