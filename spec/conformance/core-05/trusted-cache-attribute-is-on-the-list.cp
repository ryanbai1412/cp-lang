// expect: ok, output "1 1"
// rule: 05.1.1
// `@cache` is on the closed list of trusted attributes: its struct's own methods write the field.
struct Root:
    @cache var seen: List<Int>
    fn get(self, i: Int) -> Int:
        self.seen[i] = 1
        self.seen[i]
let r = Root(seen: [0, 0])
print(r.get(0), r.get(1))
