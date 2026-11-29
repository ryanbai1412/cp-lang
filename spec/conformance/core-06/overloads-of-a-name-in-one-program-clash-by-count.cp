// expect: E0702
// rule: 06.1.6
// Two of a program's own `gen` fns taking one positional argument each are one fn twice:
// whether forms clash is their counts and labels, whatever the name (decision 728).
fn gen(x: Int) -> Int = x + 1
fn gen(y: Int) -> Int = y + 2  // <- here
print(gen(3))
