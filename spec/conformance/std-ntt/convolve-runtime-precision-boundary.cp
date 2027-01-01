// expect: ok, output "YES YES"
// input: "2000000000\n"
// tool: run --release --checks all
// timeout: 60
// These transform lengths straddle the split FFT's precision bound. Check
// the full judge workload against direct coefficients on both paths.
let m = read<Int>()
type R = Mod(m)
let la: List<R> = [R(1_999_999_999 - i * 15_485_863) for i in 0..17_000]
let lb: List<R> = [R(i * 32_452_843 + 1) for i in 0..16_000]
let lc = convolve(la, lb)
fn at<T: Add + Mul + Clone>(a: List<T>, b: List<T>, k: Int, zero: T) -> T:
    var s = zero.clone()
    for i in max(0, k - b.len + 1)..=min(k, a.len - 1): s = s + a[i] * b[k - i]
    s
let sa = la.take(8_000).collect()
let sb = lb.take(8_000).collect()
let sc = convolve(sa, sb)
let near = [sc[k] == at(sa, sb, k, R(0)) for k in [0, 4_321, 7_999, 12_345, 15_998]].all(x => x)
let sampled = [lc[k] == at(la, lb, k, R(0)) for k in [0, 1, 999, 16_000, 16_999, 25_000, 32_998]].all(x => x)
print(yes(lc.len == 32_999 and sampled), yes(sc.len == 15_999 and near))
