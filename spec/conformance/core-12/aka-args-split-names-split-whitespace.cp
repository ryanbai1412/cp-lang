// expect: E0303
// rule: R12.13.4
// has: "`split` with 0 arguments is spelled `split_whitespace`: `line.split_whitespace()`"
// Python's `line.split()` names `split_whitespace`, a free fn on `Str` that std's
// `@aka(split, args: 0)` marks, while `split` with its separator is still `split`.
let line = "a b"
print(line.split(' ').count())
print(line.split().count())  // <- here
