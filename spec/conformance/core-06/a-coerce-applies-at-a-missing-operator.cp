// expect: ok, output "8"
// rule: R06.4.12
// gap: @coerce at members and operators (decision 750) is not implemented yet
struct Box:
    v: Int
@coerce
fn unbox(b: Box) -> Int = b.v
print(Box(7) + 1)
