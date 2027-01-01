// expect: ok, output "17 9"
// rule: 06.1.3
struct Scale(by: Int):
    fn apply(self, offset: Int, (x, (_, y)): (Int, (Int, Int))) -> Int:
        return offset + self.by * x + y
fn second<T: Clone>((_, x): (T, T)) -> T = x.clone()
print(Scale(3).apply(1, (4, (0, 4))), second((5, 9)))
