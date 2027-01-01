//! The shards CI's conform job splits the cases into (`cpl_cases::shard`, check case.shards):
//! every id in exactly one, dealt the same whatever order the cases come in, and the slowest
//! shard's recorded cost under half nextest's timeout for the case run, so a runner 1.7x slow
//! still finishes; and CI runs the shard count the deal is for.

use cpl_cases::run::{all_cases, parallel};
use cpl_cases::shard::{parse_costs, parse_times, read_costs, shard_spec, Shards, CI_SHARDS};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.canonicalize().expect("the checkout's root")
}

fn read(root: &Path, file: &str) -> String {
    std::fs::read_to_string(root.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

#[test]
fn every_id_is_in_exactly_one_shard() {
    let root = root();
    let ids: Vec<String> = all_cases(&root).into_iter().map(|(id, _)| id).collect();
    assert!(ids.len() > 4000, "{} cases", ids.len());
    let costs = read_costs(&root).unwrap();
    let unknown = ["next/n_a.cp", "std-seq/x.cp", ""];
    for n in [1, 2, 8, CI_SHARDS] {
        let dealt = Shards::cases(&root, n).unwrap();
        let reversed = Shards::deal(ids.iter().rev().map(String::as_str), &costs, n);
        assert_eq!(dealt, reversed, "{n} shards dealt by the cases' order");
        for id in ids.iter().map(String::as_str).chain(unknown) {
            let of = (1..=n).filter(|&i| dealt.contains(id, i)).count();
            assert_eq!(of, 1, "{id} in {of} of {n} shards");
        }
    }
    assert_eq!(shard_spec("3/8"), (3, 8));
    for bad in ["0/8", "9/8", "8", "a/b"] {
        assert!(
            std::panic::catch_unwind(|| shard_spec(bad)).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn the_costliest_case_goes_to_the_least_loaded_shard() {
    let costs: BTreeMap<String, u64> = [("a", 500), ("b", 300), ("c", 300), ("d", 100)]
        .map(|(id, ms)| (id.to_string(), ms))
        .into();
    // `e` has no cost: the median, 300; ties go by id, then to the lowest shard.
    let s = Shards::deal(["e", "d", "c", "b", "a"], &costs, 2);
    let got: Vec<u64> = ["a", "b", "c", "d", "e"].map(|id| s.of(id)).into();
    assert_eq!(got, [1, 2, 2, 2, 1]);
    assert_eq!(s.loads(), [800, 700]);
}

#[test]
fn a_costs_file_is_read_whole_or_refused() {
    let costs = parse_costs("case\tms\na.cp\t100\nb.cp\t200\n").unwrap();
    assert_eq!(costs.len(), 2);
    assert_eq!(parse_costs("case\tms\n").unwrap().len(), 0);
    for (text, at) in [
        ("", "line 1"),
        ("id\tms\na.cp\t100\n", "line 1"),
        ("a.cp\t100\n", "line 1"),
        ("case\tms\na.cp\t100\nb.cp 200\n", "line 3"),
        ("case\tms\na.cp\t1e3\n", "line 2"),
        ("case\tms\na.cp\t100\na.cp\t200\n", "line 3"),
        ("case\tms\n\t100\n", "line 2"),
    ] {
        let e = parse_costs(text).expect_err(text);
        assert!(e.starts_with(at), "{text:?}: {e}");
    }
    assert_eq!(parse_times("a.cp\t100\n").unwrap().len(), 1);
    assert!(parse_times("case\tms\n").unwrap_err().starts_with("line 1"));
    let nowhere = std::env::temp_dir().join("cpl-no-checkout");
    let e = read_costs(&nowhere).unwrap_err();
    assert!(e.contains("tests/case-ms.tsv"), "{e}");
}

/// The case run's nextest timeout, in ms: its `slow-timeout` period times `terminate-after`.
fn timeout_ms(nextest: &str) -> u64 {
    let at = nextest
        .find("test(=every_case_has_its_recorded_status)")
        .expect("nextest.toml has the case run's override");
    let line = nextest[at..]
        .lines()
        .find(|l| l.contains("slow-timeout"))
        .unwrap();
    let num = |key: &str| -> u64 {
        let rest = &line[line.find(key).unwrap_or_else(|| panic!("{key} in {line}")) + key.len()..];
        let digits: String = (rest.chars())
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().unwrap()
    };
    assert!(line.contains("s\""), "{line}: want a period in seconds");
    num("period") * num("terminate-after") * 1000
}

/// conformance.yml's conform matrix is `1/N` to `N/N` for `N` = [`CI_SHARDS`], and the docs say `N`.
#[test]
fn ci_runs_the_shards_the_deal_is_for() {
    let root = root();
    let n = CI_SHARDS;
    let ci = read(&root, ".github/workflows/conformance.yml");
    let matrix = (ci.lines())
        .find_map(|l| l.trim().strip_prefix("shard: [\""))
        .expect("conformance.yml's conform matrix");
    let want: Vec<String> = (1..=n).map(|i| format!("\"{i}/{n}\"")).collect();
    assert_eq!(format!("[\"{matrix}"), format!("[{}]", want.join(", ")));
    assert!(ci.contains("cargo nextest archive -p cpl-cases-bin --test programs"));
    assert!(ci.contains("python3 scripts/test_map.py --ci cases --archive-file programs.tar.zst"));
    let doc = read(&root, "handbook/process/landing-and-ci.md");
    for said in [
        format!("CPL_NEXT_SHARD=3/{n} "),
        format!("({n} shards of the case lists)"),
    ] {
        assert!(
            doc.contains(&said),
            "handbook/process/landing-and-ci.md does not say {said:?}"
        );
    }
}

/// Each shard's recorded cost runs on `parallel`'s threads on CI's 4-core runner; the slowest
/// projects at most half the timeout, so a runner 1.7x slow (as run 47337023884's shard 11
/// was) still finishes, and the check fails before cases grow into that margin.
#[test]
fn the_slowest_shard_projects_under_the_timeout() {
    let root = root();
    let n = CI_SHARDS;
    let timeout = timeout_ms(&read(&root, ".config/nextest.toml"));
    let threads = parallel::threads(4).max(1) as u64;
    let dealt = Shards::cases(&root, n).unwrap();
    let projected: Vec<u64> = dealt.loads().iter().map(|ms| ms / threads / 1000).collect();
    let max = projected.iter().max().copied().unwrap_or(0);
    println!("projected seconds per shard of {n}: {projected:?}");
    assert!(
        max * 1000 * 2 <= timeout,
        "the slowest of {n} shards projects {max} s on {threads} threads, over half the {} s timeout: {projected:?}",
        timeout / 1000
    );
}
