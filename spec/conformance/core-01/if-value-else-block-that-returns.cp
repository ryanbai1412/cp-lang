// expect: ok, output "3\nnone\n-1"
// rule: 01.7.1
// An `else:` block that ends in `return` gives no value; the `if` takes the other arm's type.
fn f(o: ?Int) -> Int:
    let x = if let d = o: d else:
        print("none")
        return -1
    x + 1
print(f(Some(2)))
print(f(None))
