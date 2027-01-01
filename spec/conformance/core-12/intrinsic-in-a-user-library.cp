// expect: ok
// rule: 12.14.4
// cpp: readable
// has: "cpl_popcount((uint64_t)(INT64_C(7)))"
// lacks: "// ones"
// file: cp.toml "[libs]\nbits = \"bits\"\n"
// file: bits/lib.toml "name = \"bits\"\n"
// file: bits/word.cp "pub fn ones(x: Int) -> Int = @intrinsic(\"popcount\")\n"
// Any library may write `@intrinsic`: a library fn on the table emits the same C++ as std's.
use bits.word.{ones}
print(ones(7))
