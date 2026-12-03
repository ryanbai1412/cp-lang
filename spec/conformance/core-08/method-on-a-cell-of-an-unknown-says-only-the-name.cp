// expect: E0201
// rule: 08.1.4
// lacks: "E0701"
// A cell of a list built from an unknown name is that name's error: a method two traits give is
// not ambiguous on it.
let layer = [missing_name for z in 0..3] // <- here
print(layer[0].fold(1, 2))
