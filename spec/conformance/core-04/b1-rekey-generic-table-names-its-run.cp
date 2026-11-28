// expect: E0301
// rule: 04b.1.7 04b.5.3
fn tens<S: Indexed<K, T>, K, T>(s: S) -> [K]Int:
    var z = List.filled(s.len, 0)
    for i in 0..s.len: z[i] = i * 10
    z.rekey(s.keys) // <- here
