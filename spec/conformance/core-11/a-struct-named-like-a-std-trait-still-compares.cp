// expect: ok, output "same differ\nafter"
// rule: 11.2.3 08.1.6
// A program's `struct Eq` shadows std's trait in the program, but the `==` and `<` a struct derives
// still name std's traits where they are declared.
struct Eq(a: Int)
struct Ord(b: Int)
let say = (t: Bool) => if t: "same" else: "differ"
print(say(Eq(3) == Eq(3)), say(Eq(3) == Eq(4)))
print(if Ord(5) < Ord(2): "before" else: "after")
