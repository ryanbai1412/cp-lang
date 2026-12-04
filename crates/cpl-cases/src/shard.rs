//! The shards CI splits the conformance cases into, one `CPL_NEXT_SHARD=i/n` per part: dealt
//! by each case's cost in [`COSTS`], so every shard takes about the same time.

use std::collections::BTreeMap;
use std::path::Path;

/// Each case's cost, `case<TAB>ms`, from CI's shards' `times.tsv` (`cpl-cases merge`).
pub const COSTS: &str = "tests/case-ms.tsv";
/// Costs round up to this many ms, so ordinary noise doesn't churn [`COSTS`].
pub const BUCKET_MS: u64 = 100;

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

/// `ms` rounded up to whole buckets, at least one.
pub fn bucket(ms: u64) -> u64 {
    ms.div_ceil(BUCKET_MS).max(1) * BUCKET_MS
}

/// The rows of a costs or `times.tsv` file; a line that is no `ID<TAB>MS` (the header) is skipped.
pub fn parse_costs(text: &str) -> BTreeMap<String, u64> {
    (text.lines())
        .filter_map(|l| l.split_once('\t'))
        .filter_map(|(id, ms)| Some((id.to_string(), ms.trim().parse().ok()?)))
        .collect()
}

pub fn render_costs(costs: &BTreeMap<String, u64>) -> String {
    let rows: String = costs
        .iter()
        .map(|(id, ms)| format!("{id}\t{ms}\n"))
        .collect();
    format!("case\tms\n{rows}")
}

/// [`COSTS`] in the checkout at `root`.
pub fn read_costs(root: &Path) -> BTreeMap<String, u64> {
    parse_costs(&std::fs::read_to_string(root.join(COSTS)).unwrap_or_default())
}

/// Which of `n` shards each id is in.
#[derive(Debug, PartialEq, Eq)]
pub struct Shards {
    n: u64,
    of: BTreeMap<String, u64>,
    loads: Vec<u64>,
}

impl Shards {
    /// Deals `ids` to `n` shards, longest first: by cost descending, then id, each to the shard
    /// with the least cost so far, then the lowest index. An id with no cost costs the median
    /// of the others'.
    pub fn deal<'a>(
        ids: impl IntoIterator<Item = &'a str>,
        costs: &BTreeMap<String, u64>,
        n: u64,
    ) -> Shards {
        assert!(n >= 1, "{n} shards");
        let mut ids: Vec<&str> = ids.into_iter().collect();
        ids.sort_unstable();
        ids.dedup();
        let mut known: Vec<u64> = ids
            .iter()
            .filter_map(|id| costs.get(*id).copied())
            .collect();
        known.sort_unstable();
        let median = known.get(known.len() / 2).copied().unwrap_or(BUCKET_MS);
        let cost = |id: &str| costs.get(id).copied().unwrap_or(median);
        ids.sort_by(|a, b| cost(b).cmp(&cost(a)).then(a.cmp(b)));
        let mut loads = vec![0; n as usize];
        let mut of = BTreeMap::new();
        for id in ids {
            let least = (0..loads.len()).min_by_key(|&s| (loads[s], s)).unwrap();
            loads[least] += cost(id);
            of.insert(id.to_string(), least as u64 + 1);
        }
        Shards { n, of, loads }
    }

    /// The conformance cases of the checkout at `root` ([`crate::run::all_cases`]) dealt by
    /// [`COSTS`]: what every suite over the cases shards by, so a case is in one shard in all.
    pub fn cases(root: &Path, n: u64) -> Shards {
        let cases = crate::run::all_cases(root);
        Shards::deal(
            cases.iter().map(|(id, _)| id.as_str()),
            &read_costs(root),
            n,
        )
    }

    /// The shard `id` is in, 1-based; a dealt id where it was dealt, any other by a hash of the
    /// id alone, so a listed id that names no case still falls in exactly one shard, which
    /// reports it.
    pub fn of(&self, id: &str) -> u64 {
        self.of
            .get(id)
            .copied()
            .unwrap_or_else(|| hashed(id, self.n))
    }

    pub fn contains(&self, id: &str, i: u64) -> bool {
        self.of(id) == i
    }

    /// Each shard's summed cost, in ms.
    pub fn loads(&self) -> &[u64] {
        &self.loads
    }
}

/// `Some(i/n)`'s membership test over the conformance cases of `root`, or one taking every id.
pub fn picker(root: &Path, shard: Option<(u64, u64)>) -> impl Fn(&str) -> bool {
    let dealt = shard.map(|(i, n)| (i, Shards::cases(root, n)));
    move |id: &str| dealt.as_ref().is_none_or(|(i, s)| s.contains(id, *i))
}

/// The shard of `n`, 1-based, a hash of `id` names.
pub fn hashed(id: &str, n: u64) -> u64 {
    let hash = id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    hash % n + 1
}
