// expect: ok, output "YES\nYES\nYES\nYES"
type Z = Mod<17>
var a = [Z(1), Z(0), Z(0), Z(0)]
ntt(mut a)
print(yes(a == [Z(1), Z(1), Z(1), Z(1)]))
var b = [Z(1), Z(2), Z(3), Z(4)]
ntt(mut b)
// Four terms distinguish bit-reversed frequency order from natural order.
var c = [Z(1), Z(2), Z(3), Z(4)]
ntt(mut c, bit_reversed: true)
let reversed = not (c == b)
ntt(mut b, inverse: true)
print(yes(b == [Z(1), Z(2), Z(3), Z(4)]))
ntt(mut c, inverse: true, bit_reversed: true)
print(yes(reversed and c == b))
type Q = Mod<998244353>
var d: List<Q> = [Q(3), Q(1), Q(4), Q(1), Q(5), Q(9), Q(2), Q(6)]
ntt(mut d)
ntt(mut d, inverse: true)
print(yes(d == [Q(3), Q(1), Q(4), Q(1), Q(5), Q(9), Q(2), Q(6)]))
