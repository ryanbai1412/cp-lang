// expect: E0602
// rule: 05.8.2 12.4.6
struct Counter:
    var xs: List<Int>
    fn bump(mut self, row: List<Int>) -> Int:
        xs.push(9)
        row.len
var cs = [Counter([7])]
let result = cs[0].bump(cs[0].xs)  // <- here
print(result, cs[0].xs.len)
