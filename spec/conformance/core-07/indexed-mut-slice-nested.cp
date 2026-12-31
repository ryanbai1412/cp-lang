// expect: ok, output "1 9 3 1 2 3"
// rule: 07.5.11
fn change(mut a: IndexedMut<Int, List<Int>>):
    a[1][0] = 9
var rows = [[1], [2], [3]]
let saved = rows.clone()
change(mut rows[1..])
print(rows[0][0], rows[1][0], rows[2][0], saved[0][0], saved[1][0], saved[2][0])
