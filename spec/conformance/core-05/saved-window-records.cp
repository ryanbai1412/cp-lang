// expect: ok, output "0 7 7\n9"
// rule: 05.5.3 07.6.2
// input: "8\n"
// Moving the list transfers the records. Only the source owns their data.
fn keep(n: Int):
    var source = List(0..n)
    var saved = []
    for w in source.windows(2):
        saved.push(w)
    let moved = saved
    print(moved[0].first!, moved[n - 2].last!, moved.len)
    source.push(n)
    print(source.len)
keep(read<Int>())
