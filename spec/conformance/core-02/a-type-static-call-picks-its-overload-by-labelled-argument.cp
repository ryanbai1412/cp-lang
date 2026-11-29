// expect: ok, output "2 6 6 4"
struct Box<T>(pub d: List<T>):
    pub fn filled(n: Int, x: T) -> Box<T> = Box(List.filled(n, x))
    pub fn filled(n: Int, x: T, by: Int) -> Box<T> = Box(List.filled(n * by, x))
let a = Box<?Int>.filled(2, None)
let b = Box<?Int>.filled(2, None, by: 3)
let c = Box.filled(2, 1, by: 3)
let d = Box.filled(4, Some(1))
print(a.d.len, b.d.len, c.d.len, d.d.len)
