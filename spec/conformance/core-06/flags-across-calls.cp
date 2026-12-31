// expect: ok, output "7\n11\n7"
// rule: 06.3.4
// A fixed flag in a generator and a varying flag in its callback reach different arms.
fn choose(first: Bool) -> Int = if first: 7 else: 11
fn flags(both: Bool) -> yields Bool:
    yield true
    if both: yield false
for flag in flags(true):
    print(choose(flag))
print(choose(true))
