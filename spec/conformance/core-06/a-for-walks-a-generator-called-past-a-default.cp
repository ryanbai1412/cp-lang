// expect: ok, output "3 4\n3\n2 3"
// rule: 06.3.1 07.7.10
// A generator call that skips a defaulted parameter to name a later one reads its arguments
// first, then walks like any other generator call: in a `for`, a comprehension and `.runs`.
fn upto(n: Int, by: Int -> Int = x => x, keep: ?(Int -> Bool) = None) -> yields Int:
    for i in 0..n:
        if let Some(k) = keep:
            if k(by(i)): yield by(i)
        else:
            yield by(i)

let big = (x: Int) => x > 2
print([i for i in upto(5, keep: big)])
for i in upto(4, keep: x => x == 3): print(i)
print([r.len for r in [1, 2, 4, 5, 6].runs(link: (x, y) => y == x + 1)])
