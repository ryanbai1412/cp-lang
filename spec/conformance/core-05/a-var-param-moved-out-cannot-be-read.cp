// expect: E0608
// rule: 05.2.3
// A `var` param owns its argument, so once the body moves it out, the param is gone.
fn both(var x: List<Int>) -> (List<Int>, List<Int>):
    let y = x
    (y, x) // <- here
print(both([1]))
