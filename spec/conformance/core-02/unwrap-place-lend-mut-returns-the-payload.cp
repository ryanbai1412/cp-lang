// expect: ok, output "11 0 7"
// rule: 02.4.10
// `lend mut slots[i]!` returns the payload place of an optional slot (R02.4.10).
struct Slots:
    slots: List<?Int>

    fn at(mut self, i: Int) -> lends mut Int:
        lend mut slots[i]!

var s = Slots([Some(1), None, Some(3)])
s.at(0) += 10
s.at(2) = 7
print(s.slots[0]!, s.slots[1] ?? 0, s.slots[2]!)
