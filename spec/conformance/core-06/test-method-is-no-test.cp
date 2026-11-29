// expect: ok, output "2"
// rule: 06.4.17
struct S(a: Int)
impl S:
    @test
    fn t(self) -> Int = self.a + 1
print(S(1).t())
