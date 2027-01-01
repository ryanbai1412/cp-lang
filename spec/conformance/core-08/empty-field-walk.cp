// expect: ok, output "0 2"
// rule: 08.2.13
fn total<T>(x: T) -> Int where fields(T): Show:
    var n = 0
    for v in fields(x): n += v.show().len
    n
print(total(()), total((3, 4)))
