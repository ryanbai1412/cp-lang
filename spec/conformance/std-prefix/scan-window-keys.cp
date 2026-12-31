// expect: ok, output "3 0 2 5 5 3 0 1 0 6 4"
// rule: 07.1.6
let a = [9, 2, 3, 9]
let p = a[1..3].scan(+)
let s = a[1..3].rev.scan(+)
let e = a[2..2].scan(+)
let t = [4, 2].rekey(1000000000..1000000002)
let q = Prefix<Int, Int>(t)
print(p.len, p.prefix(1), p.prefix(2), p.prefix(3), s.cut(0), s.cut(1), s.cut(2), e.len, e.all, q.all, q.prefix(1000000001))
