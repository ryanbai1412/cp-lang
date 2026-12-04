// expect: ok, output "2 1 | 2"
// rule: 06.4.14
// A `List<T>` is `Hash` element by element when `T` is, so equal lists key one `HashMap` entry
// and a list keys `tally(by:)`.
var seen = HashMap<List<Int>, Int>()
seen[[1, 2]] += 1
seen[[2, 1].sorted()] += 1
seen[[3]] += 1
let words = ["ab", "ba", "cd"]
let groups = words.tally(by: w => w.sorted())
print(seen[[1, 2]], seen[[3]], "|", groups.len)
