// expect: E0603
// rule: 05.10.2
// A heap parameter is the caller's value, so a closure always captures it by reference.
fn size(xs: List<Int>) -> (() -> Int):
    () => xs.len // <- here
