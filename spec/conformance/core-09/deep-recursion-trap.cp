// expect: R0601 (checked)
// rule: 13.1.2
// timeout: 120
// Each traced call also shows its argument. Use a 4 MiB judge to reach
// the counted limit without keeping millions of frames of trace data.
// file: cp.toml "[judge.generic]\nmemory_mb = 4\n"
fn f(k: Int) -> Int = if k == 0: 0 else: 1 + f(k - 1) // <- here
print(f(100_000_000))
