//! Check libart.codec-roundtrip: representative persisted types decode to what was encoded,
//! the writer refuses what the decoder would reject, and the heap counter sees sharing.
mod toy;

use cpl_persist::{open, persist, Decode, Encode, Refused, Writer, MAX_DEPTH};
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Shape {
    Unit,
    Tuple(u8, bool),
    Named { at: u32, label: Arc<str> },
    Boxed(Box<Shape>),
}
persist!(enum Shape { Unit, Tuple(a, b), Named { at, label }, Boxed(inner) });

#[derive(Debug, Clone, PartialEq, Eq)]
struct Pair<T>(T, T);
persist!(Pair<T>(a, b));

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Marker;
persist!(Marker);

#[derive(Debug, Clone, PartialEq, Eq)]
struct Tree {
    kids: Vec<Tree>,
}
persist!(Tree { kids });

#[derive(Debug, Clone, PartialEq, Eq)]
struct Every {
    small: (u8, i8, u16, i16),
    wide: (u32, i32, u64, i64, usize),
    flags: (bool, char, (), Marker),
    text: (String, Arc<str>, Option<Arc<str>>),
    shapes: Vec<Shape>,
    by_name: BTreeMap<Arc<str>, Pair<i64>>,
    boxed: Box<Option<Box<Tree>>>,
    shared: Arc<Vec<u64>>,
}
persist!(Every {
    small,
    wide,
    flags,
    text,
    shapes,
    by_name,
    boxed,
    shared
});

/// `entries` written as section `s`, read back, and the written and decoded heaps.
fn round_trip<K, V>(entries: Vec<(K, V)>) -> (Vec<(K, V)>, u64, u64)
where
    K: Encode + Decode + Clone + 'static,
    V: Encode + Decode + Clone + 'static,
{
    let mut w = Writer::new();
    w.section("s", entries);
    let written = w.finish(toy::HEAD, toy::fnv).expect("encodes");
    let artifact = open(&written.bytes, &toy::WANT_HEAD, toy::fnv).expect("opens");
    let decoded = artifact
        .section::<K, V>("s")
        .expect("decodes")
        .expect("has s");
    let heap = artifact.strings_heap() + decoded.heap;
    (decoded.entries, written.computed_heap, heap)
}

fn assert_round_trips<K, V>(mut entries: Vec<(K, V)>)
where
    K: Encode + Decode + Clone + Ord + Debug + 'static,
    V: Encode + Decode + Clone + PartialEq + Debug + 'static,
{
    let (mut got, _, _) = round_trip(entries.clone());
    got.sort_by(|a, b| a.0.cmp(&b.0));
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(got, entries);
}

fn every(seed: u32) -> Every {
    let name: Arc<str> = Arc::from(format!("n{seed}"));
    let leaf = || Tree { kids: vec![] };
    Every {
        small: (u8::MAX, i8::MIN, u16::MAX, i16::MIN),
        wide: (u32::MAX, i32::MIN, u64::MAX, i64::MIN, u32::MAX as usize),
        flags: (seed.is_multiple_of(2), char::MAX, (), Marker),
        text: ("plain ✓".to_owned(), name.clone(), Some(name.clone())),
        shapes: vec![
            Shape::Unit,
            Shape::Tuple(7, true),
            Shape::Named {
                at: seed,
                label: name.clone(),
            },
            Shape::Boxed(Box::new(Shape::Boxed(Box::new(Shape::Unit)))),
        ],
        by_name: [(name, Pair(-1, i64::MAX)), (Arc::from(""), Pair(0, 1))].into(),
        boxed: Box::new(Some(Box::new(Tree {
            kids: vec![leaf(), Tree { kids: vec![leaf()] }],
        }))),
        shared: Arc::new(vec![0, 1, u64::MAX]),
    }
}

#[test]
fn representative_types_round_trip() {
    assert_round_trips((0..5).map(|i| (i, every(i))).collect());
    assert_round_trips(vec![
        (Shape::Unit, Marker),
        (Shape::Tuple(1, false), Marker),
    ]);
    assert_round_trips(vec![((Arc::<str>::from("k"), 3u8), Pair(Some('x'), None))]);
    assert_round_trips(Vec::<(u64, u64)>::new());
}

#[test]
fn varint_edges_round_trip() {
    let edges = [
        0,
        1,
        0x7f,
        0x80,
        0x3fff,
        0x4000,
        u64::MAX >> 1,
        u64::MAX - 1,
        u64::MAX,
    ];
    assert_round_trips(
        edges
            .iter()
            .map(|&v| (v, (v as i64, v as i32, v as u16)))
            .collect(),
    );
}

fn chain(depth: u32) -> Tree {
    (1..depth).fold(Tree { kids: vec![] }, |t, _| Tree { kids: vec![t] })
}

#[test]
fn depth_cap_is_exact_on_encode() {
    assert_round_trips(vec![(0u8, chain(MAX_DEPTH))]);
    let mut w = Writer::new();
    w.section("s", vec![(0u8, chain(MAX_DEPTH + 1))]);
    assert_eq!(w.finish(toy::HEAD, toy::fnv), Err(Refused::TooDeep));
}

#[test]
#[cfg(target_pointer_width = "64")]
fn usize_over_u32_is_refused() {
    let wide = u32::MAX as usize + 1;
    let mut w = Writer::new();
    w.section("s", vec![(0u8, wide)]);
    assert_eq!(
        w.finish(toy::HEAD, toy::fnv),
        Err(Refused::Wide(wide as u64))
    );
}

#[test]
fn zero_width_sequences_are_refused() {
    let mut w = Writer::new();
    w.section("s", vec![(0u8, vec![(); 3])]);
    assert_eq!(w.finish(toy::HEAD, toy::fnv), Err(Refused::ZeroWidth));
    let mut w = Writer::new();
    w.section("s", vec![((), ())]);
    assert_eq!(w.finish(toy::HEAD, toy::fnv), Err(Refused::ZeroWidth));
}

#[test]
fn equal_keys_and_names_are_refused() {
    let mut w = Writer::new();
    w.section("s", vec![(Arc::<str>::from("a"), 1u8), (Arc::from("a"), 2)]);
    assert_eq!(
        w.finish(toy::HEAD, toy::fnv),
        Err(Refused::SameKey("s".into()))
    );
    let mut w = Writer::new();
    w.section("s", vec![(1u8, 1u8)]);
    w.section("s", vec![(2u8, 2u8)]);
    assert_eq!(
        w.finish(toy::HEAD, toy::fnv),
        Err(Refused::SameSection("s".into()))
    );
}

#[test]
fn heap_counter_sees_lost_and_gained_sharing() {
    let shared = Arc::new(vec![7u64; 10]);
    let (_, computed, decoded) = round_trip(vec![(1u8, shared.clone()), (2, shared)]);
    let one = 2 * size_of::<usize>() + size_of::<Vec<u64>>() + 10 * size_of::<u64>();
    assert_eq!(
        decoded - computed,
        one as u64,
        "each Arc<T> decodes as its own copy"
    );

    let (a, b): (Arc<str>, Arc<str>) = (Arc::from("same"), Arc::from("same"));
    let (_, computed, decoded) = round_trip(vec![(1u8, a), (2, b)]);
    let one = 2 * size_of::<usize>() + "same".len();
    assert_eq!(
        computed - decoded,
        one as u64,
        "equal strings share one table entry"
    );
}
