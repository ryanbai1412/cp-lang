// expect: ok, output "7 2 1"
// rule: 06.4.2
@get fn swap(self: (Int, Int)) -> Int = self.0 + self.1
var a = 1
var b = 2
swap(mut a, mut b)
print((3, 4).swap, a, b)
