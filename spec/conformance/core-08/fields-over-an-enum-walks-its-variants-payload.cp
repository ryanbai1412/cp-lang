// expect: ok, output "3\n4\nx"
// rule: 08.2.12
// engines: next
// Over an enum, `fields` walks the payload of the variant the value is (decision 28.6).
enum Shape:
    Dot
    Circle(r: Int)
    Rect(w: Int, h: Str)
for s in [Shape.Dot, Shape.Circle(3), Shape.Rect(4, "x")]:
    for f in fields(s): print(f)
