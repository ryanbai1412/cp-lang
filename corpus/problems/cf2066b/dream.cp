// With no zero the whole sequence is magical. Otherwise at most one zero can
// stay, and the leftmost is the best one to keep: that subsequence is magical
// exactly when every prefix minimum is at least the MEX of what follows it.
@!multitest
let n: 1..=2e5 = read()
let a = read<[n]0..=1e9>()
let first = a.keys.find(i => a[i] == 0) ?? return print(n)
let b = [x for (i, x) in a.items if x != 0 or i == first]
let low = b.scan(min)
var seen: [0..=b.len]Bool = false
var mex: [0..=b.len]Int = 0
for i in (0..b.len).rev:
    if b[i] <= b.len: seen[b[i]] = true
    mex[i] = mex[i + 1]
    while seen[mex[i]]: mex[i] += 1
print(n - a.count(x => x == 0) + Int((1..b.len).all(i => low.cut(i) >= mex[i])))
