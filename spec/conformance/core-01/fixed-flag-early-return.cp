// expect: ok, output "-1"
// rule: 01.7.1
// The only caller selects the arm that leaves before storing the expression result.
fn f(flag: Bool) -> Int:
    let x = if flag: 4 else:
        return -1
    x + 1
print(f(false))
