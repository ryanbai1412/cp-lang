// The fn a call resolves to comes first, then the other fns of its name; a call that no fn of
// the name takes yet shows them all (signature.md §1, R06.1.6).
fn pick(xs: List<Int>) -> Int = 0
fn pick(xs: List<Int>; by: Int -> Int) -> Int = 1
fn pick(xs: List<Int>; cmp: (Int, Int) -> Bool) -> Int = 2

fn run() -> Int:
    let a = pick([1], ‸1)
    let b = pick([1], by: ‸2x => x)
    let c = pick(‸3[1])
    let d = pick([1], cmp: ‸4
    0
// expect 1: fn pick(xs: List<Int>; by: Int -> Int) -> Int @ xs: List<Int>, fn pick(xs: List<Int>; cmp: (Int, Int) -> Bool) -> Int @ xs: List<Int>, fn pick(xs: List<Int>) -> Int @ xs: List<Int>
// expect 2: fn pick(xs: List<Int>; by: Int -> Int) -> Int @ by: Int -> Int, fn pick(xs: List<Int>) -> Int @ no parameter, fn pick(xs: List<Int>; cmp: (Int, Int) -> Bool) -> Int @ no parameter
// expect 3: fn pick(xs: List<Int>) -> Int @ xs: List<Int>, fn pick(xs: List<Int>; by: Int -> Int) -> Int @ xs: List<Int>, fn pick(xs: List<Int>; cmp: (Int, Int) -> Bool) -> Int @ xs: List<Int>
// expect 4: fn pick(xs: List<Int>; cmp: (Int, Int) -> Bool) -> Int @ cmp: (Int, Int) -> Bool, fn pick(xs: List<Int>) -> Int @ no parameter, fn pick(xs: List<Int>; by: Int -> Int) -> Int @ no parameter
// expect-diags: E0101@418..419, E0302@434..435
