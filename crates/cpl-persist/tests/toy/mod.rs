//! The toy section (check libart.deterministic): a few items keyed by name, sharing strings,
//! whose payload is pinned in `WANT` so native and wasm32 encodes must agree byte for byte.
#![allow(dead_code)]
use cpl_persist::{persist, Head, Writer, Written};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub arity: u32,
    pub doc: Option<Arc<str>>,
    pub uses: Vec<Arc<str>>,
    pub tags: BTreeMap<Arc<str>, i64>,
}
persist!(Item {
    arity,
    doc,
    uses,
    tags
});

pub const HEAD: Head = Head {
    key: 0x5eed_0001,
    lib_text_hash: 0x7e47_0002,
};

/// FNV-1a, standing in for the caller's `StableHasher`.
pub fn fnv(bytes: &[u8]) -> u64 {
    let step = |h: u64, b: &u8| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3);
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, step)
}

/// The toy entries, `name -> item`; the strings repeat across entries and keys.
pub fn entries() -> Vec<(Arc<str>, Item)> {
    let s = |t: &str| -> Arc<str> { Arc::from(t) };
    let (min, max, sum) = (s("min"), s("max"), s("sum"));
    let item = |arity, doc: Option<&str>, uses: Vec<Arc<str>>, tags: &[(&str, i64)]| Item {
        arity,
        doc: doc.map(s),
        uses,
        tags: tags.iter().map(|&(t, v)| (s(t), v)).collect(),
    };
    vec![
        (
            sum.clone(),
            item(
                1,
                Some("adds"),
                vec![min.clone(), max.clone()],
                &[("fold", -3)],
            ),
        ),
        (
            max.clone(),
            item(2, None, vec![sum.clone()], &[("fold", 7), ("ord", 1)]),
        ),
        (min, item(2, Some("least"), vec![max, sum], &[])),
    ]
}

/// The toy artifact, its entries added in `order` (indexes into [`entries`]).
pub fn write(order: &[usize]) -> Written {
    let all = entries();
    let mut w = Writer::new();
    let mut lens: Vec<(Arc<str>, usize)> =
        all.iter().map(|(k, i)| (k.clone(), i.uses.len())).collect();
    lens.reverse();
    w.section("toy.lens", lens);
    w.section("toy.items", order.iter().map(|&i| all[i].clone()).collect());
    w.finish(HEAD, fnv).expect("the toy section encodes")
}

/// The toy payload, as written natively: entries sorted by key, strings numbered by first use.
pub const WANT: &[u8] = &[
    7, 3, b'm', b'a', b'x', 3, b's', b'u', b'm', 4, b'f', b'o', b'l', b'd', 3, b'o', b'r', b'd', 3,
    b'm', b'i', b'n', 5, b'l', b'e', b'a', b's', b't', 4, b'a', b'd', b'd', b's', // table
    2,    // sections
    9, b't', b'o', b'y', b'.', b'i', b't', b'e', b'm', b's', 29, 3, // toy.items: 29 bytes, 3
    0, 2, 0, 1, 1, 2, 2, 14, 3, 2, // max: arity 2, no doc, uses [sum], tags {fold: 7, ord: 1}
    4, 2, 1, 5, 2, 0, 1, 0, // min: arity 2, doc least, uses [max, sum], no tags
    1, 1, 1, 6, 2, 4, 0, 1, 2, 5, // sum: arity 1, doc adds, uses [min, max], tags {fold: -3}
    8, b't', b'o', b'y', b'.', b'l', b'e', b'n', b's', 7, 3, 0, 1, 4, 2, 1, 2, // toy.lens
];

/// What a loader of the toy artifact expects.
pub const WANT_HEAD: cpl_persist::Want = cpl_persist::Want {
    key: Some(HEAD.key),
    lib_text_hash: HEAD.lib_text_hash,
    budget: 1 << 20,
};

/// `payload` framed as the toy artifact, with a correct length and checksum: what a hostile
/// writer who knows the hash can produce.
pub fn seal(payload: &[u8]) -> Vec<u8> {
    let mut bytes = cpl_persist::MAGIC.to_vec();
    bytes.extend(HEAD.key.to_le_bytes());
    bytes.extend(HEAD.lib_text_hash.to_le_bytes());
    bytes.extend((payload.len() as u64).to_le_bytes());
    bytes.extend(payload);
    bytes.extend(fnv(&bytes).to_le_bytes());
    bytes
}

/// A payload of the string table `strings` and one section `t` whose bytes are `body`.
pub fn one_section(strings: &[&str], body: &[u8]) -> Vec<u8> {
    let mut p = vec![strings.len() as u8];
    for s in strings {
        p.push(s.len() as u8);
        p.extend(s.as_bytes());
    }
    p.extend([1, 1, b't', body.len() as u8]);
    p.extend(body);
    p
}
