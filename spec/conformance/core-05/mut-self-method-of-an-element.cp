// expect: ok, output "5\n1 2 9\n3 4"
// rule: 05.3.3
// A `mut self` method called on an element is lent the element's cell.
fn take_last(mut bs: List<List<Int>>, k: Int) -> Int:
    bs[k].pop()!
var bs = [[1, 2], [3, 4, 5]]
print(take_last(mut bs, 1))
bs[0].push(9)
print(bs)
