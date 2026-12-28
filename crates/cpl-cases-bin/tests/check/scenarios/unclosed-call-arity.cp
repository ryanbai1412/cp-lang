// `xs.push(foo(` above `xs.push(3)`, `foo` declared: one diagnostic, the parser's; the call
// it never closed says nothing of its argument count (check.md 4.3 drop at parse damage).
fn foo(x: Int) -> Int:
    return x

fn main():
    var xs: List<Int> = []
    xs.push(foo(
//         ^ E0101
    xs.push(3)
//  ^^ std.list.List<Int>
    print(xs)

main()
