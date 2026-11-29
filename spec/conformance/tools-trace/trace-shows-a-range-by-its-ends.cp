// expect: ok, output "7 7"
// rule: trace.8
// A trace shows a range by its ends, alone or as a struct's field, so a traced `0..`
// stays fast; `print` still writes every value.
struct Span:
    r: Range<Int>
    k: Int

fn size(s: Span) -> Int = s.r.len

let r = 0..
let s = Span(2..9, 7)
print(s.k, size(s))
