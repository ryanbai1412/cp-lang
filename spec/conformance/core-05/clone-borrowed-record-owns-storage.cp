// expect: ok, output "6 60"
// rule: 05.2.2 05.7.6
// The read parameter borrows its list. The clone must release its own list.
fn keep():
    var b = [5, 6, 7]
    let first = b[..2].clone()
    b[1] = 60
    print(first.last!, b[1])
keep()
