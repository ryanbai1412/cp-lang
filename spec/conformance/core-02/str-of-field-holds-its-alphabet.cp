// expect: R0201 (checked)
// rule: 02.3.2
// A field written `Str of ".."` holds the value a constructor gives it to the alphabet.
struct Bits:
    s: Str of "01"
let good = "0110"
print(Bits(s: good).s)
let bad = "0120"
print(Bits(s: bad).s) // <- here
