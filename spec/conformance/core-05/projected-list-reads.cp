// expect: ok, output "92"
// rule: 05.3.5 05.3.6
// input: "8\n"
// A scalar return consumes the view of the record's stored list.
struct Bundle:
    data: List<Int>
    fn values(self) -> lends List<Int> = data

let n = read<Int>()
let source = Bundle(data: List(0..n))
fn size() -> Int = source.values().len
fn at(i: Int) -> Int = source.values()[i]

var total = 0
for i in 0..n:
    total += at(i) + size()
print(total)
