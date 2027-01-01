// expect: ok, output "0 0\n1 3\n4\n3"
// rule: 05.5.3 07.6.2
// Both type parameters are the same written slice type. Only right stores
// borrowed records. Calls before the first push need its final layout too.
struct Buckets<A, B>(left: List<A>, right: List<B>)
fn keep():
    var a = [1, 2, 3]
    var saved = Buckets(List<Slice<List<Int>>>.new(), List.new())
    fn size() -> Int:
        return saved.right.len
    print(saved.left.len, size())
    saved.right.reserve(4)
    for w in a.chunks(2):
        saved.right.push(w)
    let moved = saved
    print(moved.right[0].first!, moved.right[1].last!)
    a.push(4)
    print(a.len)
keep()

// The borrowed part may also be the whole type parameter of a nested field.
struct Batch<B>(parts: List<Slice<B>>)
fn nested():
    var a = [1, 2, 3]
    var batch = Batch([])
    for w in a.windows(2):
        batch.parts.push(w)
    print(batch.parts[1].last!)
    a.push(4)
nested()
