// expect: ok, output "2"
// rule: 05.10.14
// The generator keeps `skip` while suspended; the loop body writes `blocked` between resumptions.
fn walk(n: Int, skip: Int -> Bool) -> yields Int:
    for i in 0..n:
        if not skip(i):
            yield i
var blocked = [false, false, false, false]
var out = 0
for v in walk(4, i => blocked[i]):
    out += v
    if v + 1 < 4:
        blocked[v + 1] = true
print(out)
