let (n, now): (1..=2e5, 0..=1439) = read()
let times: [0..n]0..=1439 = read()
var next: ?Int = None
// Keep the earliest departure you can still catch.
print(next ?? -1)
