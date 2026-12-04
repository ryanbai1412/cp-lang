// expect: E0201
// has: "`SparseTable` is a type, not a value"
// has: "`SparseTable(..)`"
// A struct in scope named where a value goes says it is a type and how its constructor makes
// one, not that nothing by that name is in scope.
use std.sparse.{SparseTable}
let t = SparseTable // <- here
print(1)
