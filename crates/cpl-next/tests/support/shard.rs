//! The shards CI splits the conformance cases into, one `CPL_NEXT_SHARD=i/n` per part.

/// `i/n` of `CPL_NEXT_SHARD`, 1 <= i <= n.
pub fn shard_spec(spec: &str) -> (u64, u64) {
    let parsed = spec
        .split_once('/')
        .and_then(|(i, n)| Some((i.trim().parse().ok()?, n.trim().parse().ok()?)));
    match parsed {
        Some((i, n)) if 1 <= i && i <= n => (i, n),
        _ => panic!("CPL_NEXT_SHARD={spec:?}: want i/n with 1 <= i <= n"),
    }
}

/// Whether case `id` is in shard `i` of `n`: by a hash of the id alone, so a listed id that
/// names no case still falls in exactly one shard, which reports it.
pub fn in_shard(id: &str, i: u64, n: u64) -> bool {
    let hash = id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    hash % n == i - 1
}
