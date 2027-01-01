// expect: ok, output "2 1"
// The comparison replaces the source. Later probes still see the original row.
domain Row = 0..1
var rows: [Row]List<Int> = [[1, 2, 3, 4]]
fn change(x: Int) -> Int:
    rows[Row(0)] = [8]
    x
fn search() -> Int = rows[Row(0)].first_ge(3, by: change) ?? -1
print(search(), rows[Row(0)].len)
