// expect: ok, output "7 9 11"
// rule: 01.6.4
struct Offset(n: Int)
impl Add<Int> for Offset:
    fn add(a, b: Int) = Offset(a.n + b)
struct Point(var x: Offset)
var o = Offset(2)
var os = [Offset(4)]
var ps = [Point(Offset(6))]
let flag = true
o += if flag: 5 else: 0
os[0] += if flag: 5 else: 0
ps[0].x += if flag: 5 else: 0
print(o.n, os[0].n, ps[0].x.n)
