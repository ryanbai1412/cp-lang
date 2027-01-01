// expect: E0703
let a = [(1, 1), (2, 2)]
let st = SegTree((+, max), a) // <- here
