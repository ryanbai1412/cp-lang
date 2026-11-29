// expect: ok, output "3 4"
// rule: 05.5.3
// A read in a way that returns is the local's last on that way, so it moves there, and the
// read after the `if` still has it on the way that does not return.
fn mk(z: Int, s: Bool) -> List<List<Int>>:
    let id = [z]
    if s:
        let r = [id]
        return r
    [id]
print(mk(3, true)[0][0], mk(4, false)[0][0])
