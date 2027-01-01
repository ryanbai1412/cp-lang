// expect: ok, output "left 7 YES"
// rule: 08.1.2
// The callback fixes the tuple shapes. Its argument fixes three distinct field types.
fn visit<T>(f: T -> (), x: T):
    f(x)
visit(((name, (n, ok))) => print(name, n, yes(ok)), ("left", (7, true)))
