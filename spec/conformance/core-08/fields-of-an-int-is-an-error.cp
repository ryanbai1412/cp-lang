// expect: E0302
// rule: 08.2.12
// engines: next
// `fields` walks a struct, record or tuple, so an `Int` is an error.
for f in fields(3): print(f)  // <- here
