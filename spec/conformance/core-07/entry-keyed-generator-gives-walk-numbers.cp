// expect: ok, output "4"
// rule: R07.9.8
// gap: entries (decision 749) are not implemented yet
fn evens(n: Int) -> yields Int:
    for i in 0..n:
        if i % 2 == 0: yield i
print(evens(10).keyed().max()!.key)
