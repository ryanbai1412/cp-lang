// `let a, b: T = v` writes `T` and `v` once: each name gets the type and its own run of the
// value, and each written name resolves once (R01.6.1, resolution.md R1).
fn main():
    var small, big: List<Int> = read()
//      ^^^^^ resolves local small
//             ^^^ resolves local big
//                  ^^^^ resolves type List
//                              ^^^^ resolves fn read
    small.push(1)
    print(big)

main()
