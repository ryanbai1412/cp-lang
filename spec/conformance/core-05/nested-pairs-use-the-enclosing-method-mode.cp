// expect: ok, output "1 2 3 4"
// rule: 05.6.5 05.8.2
struct Row:
    var xs: List<List<Int>>
    fn end(self) -> lends List<Int> = xs[0]
    fn end(mut self) -> lends mut List<Int> = xs[1]
struct Grid:
    var rows: List<Row>
    fn row(self) -> lends Row = rows[0]
    fn row(mut self) -> lends mut Row = rows[1]
var grid = [Grid([Row([[1], [2]]), Row([[3], []])])]
grid[0].row().end().push(4)
print(grid[0].row().end()[0], grid[0].rows[0].xs[1][0], grid[0].rows[1].xs[0][0], grid[0].rows[1].xs[1][0])
