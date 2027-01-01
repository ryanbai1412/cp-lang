// expect: ok, output "8 2 3 9"
// rule: 05.6.5
struct Row:
    var vals: List<Int>
    var cost: Int
fn bump(mut x: Int):
    x += 1
var rows = [Row([1, 2], 7)]
rows.at(0).vals.push(3)
rows.at(0).vals[0] = 8
rows.at(0).cost += 1
bump(mut rows.at(0).cost)
print(rows[0].vals, rows.at(0).cost)
