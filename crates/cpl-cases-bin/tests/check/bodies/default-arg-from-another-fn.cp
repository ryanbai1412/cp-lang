// A default argument is checked in the item that declares it: the caller's body holds a block
// naming that item, whose nodes are read in that item's text. Here they lie past the end of
// `main`, so a node of theirs read as `main`'s would fall outside it.
fn scaled(x: Int, unused_first: Int = 0, unused_second: Int = 0, by: Int = 10 * 10) -> Int:
    return x * by
//         ^ resolves param x
//             ^^ Int

fn main(n: Int):
    let s = scaled(n)
//          ^^^^^^ resolves fn scaled
//          ^^^^^^^^^ Int
//                 ^ Int
    print(s)

main(3)
