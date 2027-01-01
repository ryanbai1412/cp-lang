// expect: ok, output "7"
// rule: 05.6.3
// A tail lender can contain another lender that still uses a callback.
var rows: [0..1]Map<Int, Int> = Map()
fn add(by: Int):
    rows[0][1] += by
add(7)
print(rows[0][1])
