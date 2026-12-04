// close, defaults: a type argument only an omitted default's type names takes `Int`, as a
// literal does (R08.2.11).
fn keyed<K: Ord>(n: Int, by: ?(Int -> K) = None) -> List<K>:
    []
fn main():
    let k = keyed(3)
//          ^^^^^^^^ std.list.List<Int>
    print(len(k))
main()
