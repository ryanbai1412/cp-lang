// A constant end of an array axis is read once: asking whether the axis is static records
// nothing, and converting it records the constant (resolution.md R1).
const V = 10
fn main():
    var s: [0..=V]Int = 0
//              ^ resolves const V
    print(s[1])

main()
