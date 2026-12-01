// expect: ok
// idiom: A8
var c: Counter<Char, Int> = Counter()
c.add('x', 2)
c.add('x', -2)
print(c.len)
