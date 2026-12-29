// A list filled from an error, joined with another error, holds that error: a probe of the join forgets only the failures whose diagnostics it unsaid (check.md 4.3).
let t = nope
//      ^^^^ E0201
fn route(i: Int, j: Int) -> List<Int>:
    let stem = t.path(i, j)[..3]
    let detour = [x for (z, x) in stem.items if z % 2 == 0] + [x for (z, x) in stem.items.rev if z % 2 != 0]
    t.path(i, j).drop_last() + detour + t.path(j, i).drop()
