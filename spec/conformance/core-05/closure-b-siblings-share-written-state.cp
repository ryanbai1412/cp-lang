// expect: ok, output "3"
// rule: 05.10.3
fn run() -> Int:
    var cur = 0
    fn add(x: Int):
        cur += x
    fn remove(x: Int):
        cur -= x
    add(5)
    add(3)
    remove(5)
    cur
print(run())
