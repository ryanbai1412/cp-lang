// expect: ok, output "3 -1\n7"
// rule: 02.4.2
// `let (a, b) = o else:` unwraps `o` as `let x = o else:` does, then destructures the value.
fn sum(o: ?(Int, Int)) -> Int:
    let (a, b) = o else:
        return -1
    a + b
print(sum(Some((1, 2))), sum(None))
fn first(xs: List<(Int, Int)>) -> Int:
    let (k, v) = xs.first else:
        return 0
    k + v
print(first([(3, 4), (5, 6)]))
