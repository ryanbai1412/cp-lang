let (n, now): (1..=2e5, 0..=1439) = read()
let times: [0..n]0..=1439 = read()
var next: ?Int = None
for t in times:
    if t > now: next min= t
print(next ?? -1)
