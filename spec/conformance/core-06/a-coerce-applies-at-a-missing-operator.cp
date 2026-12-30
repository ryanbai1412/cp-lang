// expect: ok, output "8"
// rule: R06.4.12
struct Box:
    v: Int
@coerce
fn unbox(b: Box) -> Int = b.v
print(Box(7) + 1)
