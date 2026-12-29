// expect: ok, output "2 5 5\n2 5"
// rule: 05.3.4
// A `let` inside a nested lend, used only after the outer lend ends, is handed on through both.
fn main():
    var a = [1, 2]
    var b = [3, 4]
    let p = mut a[0]
    let q = mut b[1]
    let m = q + 1
    q += 1
    p += 1
    print(a[0], b[1], m)
    let r = mut a[1]
    let s = mut b[0]
    let n = s + 2
    r += 0
    print(r, n)
main()
