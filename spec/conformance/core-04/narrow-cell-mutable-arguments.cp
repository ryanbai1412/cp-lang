// expect: ok, output "2 255\n-4294967295 4294967298 -128 127"
// rule: 03.1.4
// Mutable parameters must see full integers, including when their cells differ in width.
type Byte = 0..=255
fn swap(mut x: Byte, mut y: Byte):
    let t = x
    x = y
    y = t
var a: List<Byte> = [255, 2]
swap(mut a[0], mut a[1])
print(a)
var b: List<0..=4294967295> = [4294967295, 0]
var c: List<-128..=127> = [-128, 127]
b.swap(0, 1)
c.reverse()
print(b[0] - b[1], b[1] + 3, c[1], c[0])
