// expect: ok, output "1 done"
// rule: trace.9
// A value whose `Show` traps shows `<traps R0203>` in its event, and the traced run goes on
// as the plain one does.
struct Q(d: Int)
impl Show for Q:
    fn show(self) -> Str = "{10 / d}"

let q = Q(0)
print(1, "done")
