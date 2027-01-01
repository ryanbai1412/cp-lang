// expect: E0606
// rule: 04.2.26
struct Table<D>:
    values: [D]Int
    fn new() -> Table<D> = Table([D] i => 0)
enum Node:
    Source
    Cell(i: Int)
let table = Table<Node>() // <- here
