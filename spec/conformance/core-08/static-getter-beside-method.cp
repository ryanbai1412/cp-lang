// expect: ok, output "7 7 12"
// rule: 08.1.4 06.4.2
trait Limit:
    @get fn limit() -> Int
trait WithOffset:
    fn limit(offset: Int) -> Int
struct K
impl Limit for K:
    @get fn limit() -> Int = 7
impl WithOffset for K:
    fn limit(offset: Int) -> Int = 7 + offset
fn read_limit<T: Limit + WithOffset>() -> Int = T.limit
print(K.limit, read_limit<K>(), K.limit(5))
