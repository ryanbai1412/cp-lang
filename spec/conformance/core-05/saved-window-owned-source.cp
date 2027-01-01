// expect: ok, output "6 60\n7 60\n3 60\n3 60"
// rule: 05.2.2 05.3.6
// The initial copy owns its list even when the same field later holds a window.
struct Saved(var value: Slice<List<Int>>)
fn keep(replace: Bool):
    for i in 0..2:
        var a = [1, 2, 3]
        var b = [5, 6 + i, 7]
        let first = b[..2].clone()
        b[1] = 60
        var saved = Saved(first)
        if replace:
            for w in a.windows(2):
                saved.value = w
        print(saved.value.last!, b[1])
        a.push(4)
keep(false)
keep(true)
