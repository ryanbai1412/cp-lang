// expect: ok, output "0 42"
// rule: 02.6.3
// With only `new()`, `Cell(x)` is `x`'s conversion to `Cell`, through its `impl Into<Cell>`.
struct Cell:
    v: Int
    pub fn new() -> Cell = Cell(0)
    pub fn of(v: Int) -> Cell = Cell(v)
impl Into<Cell> for Int:
    fn into(self) -> Cell = Cell.of(self)
print(Cell().v, Cell(42).v)
