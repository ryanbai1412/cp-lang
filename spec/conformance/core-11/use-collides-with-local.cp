// expect: E0202
// rule: 11.2.3
// has: "`dijkstra` is already imported by `use` in this file"
use std.graph.{dijkstra}
fn dijkstra() -> Int = 1 // <- here
