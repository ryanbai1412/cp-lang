// expect: ok, output "1 2 3\n1 0 3"
fn saved() -> List<Slice<List<Int>>>:
    let source = [1, 1, 2, 3, 3]
    [run for run in source.runs()]

let kept = saved()
print(kept[0].first!, kept[0].len, kept[2].last!)
var xs = [1, 2, 2, 3]
let groups = [part for part in xs.split(2)]
xs[0] = 7
xs[3] = 8
print(groups[0].first!, groups[1].len, groups[2].last!)

fn first_run() -> Slice<List<Int>>:
    let values = [6, 6, 7]
    for run in values.runs(): return run
    return kept[0]

assert first_run().first! == 6
