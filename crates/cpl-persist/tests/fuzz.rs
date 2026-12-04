//! Check libart.fuzz: seeded mutations of a valid artifact, most of them resealed with a correct
//! length and checksum, must load or fail but never panic: 3000 rounds in CI, a million nightly.
mod toy;

use cpl_persist::{open, Bad, Decode, HEADER_LEN};
use std::collections::BTreeMap;
use std::sync::Arc;

/// xorshift64*: deterministic, so a failing round replays from its seed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn mutate(rng: &mut Rng, bytes: &mut Vec<u8>) {
    const EDGES: [u8; 6] = [0, 1, 0x7f, 0x80, 0xfe, 0xff];
    for _ in 0..1 + rng.below(4) {
        let at = rng.below(bytes.len());
        match rng.below(7) {
            0 if !bytes.is_empty() => bytes[at] ^= 1 << rng.below(8),
            1 if !bytes.is_empty() => bytes[at] = rng.next() as u8,
            2 if !bytes.is_empty() => bytes[at] = EDGES[rng.below(EDGES.len())],
            3 => bytes.insert(at, EDGES[rng.below(EDGES.len())]),
            4 if !bytes.is_empty() => drop(bytes.remove(at)),
            5 => {
                let end = (at + rng.below(16)).min(bytes.len());
                let copy = bytes[at..end].to_vec();
                bytes.splice(at..at, copy);
            }
            6 => bytes.truncate(at),
            _ => {}
        }
    }
}

fn decode_as<K: Decode, V: Decode>(artifact: &cpl_persist::Artifact, name: &str) {
    let _ = artifact.section::<K, V>(name);
}

/// Opens `bytes` and decodes every section as the toy types and as unrelated ones.
fn load(bytes: &[u8]) -> Result<(), Bad> {
    let artifact = open(bytes, &toy::WANT_HEAD, toy::fnv)?;
    for name in artifact.names() {
        decode_as::<Arc<str>, toy::Item>(&artifact, name);
        decode_as::<Arc<str>, usize>(&artifact, name);
        decode_as::<u64, Vec<Option<(bool, char, String)>>>(&artifact, name);
        decode_as::<(i32, Arc<str>), BTreeMap<u16, Box<Vec<i64>>>>(&artifact, name);
    }
    Ok(())
}

#[test]
fn seeded_mutations_never_panic() {
    fuzz(3000);
}

#[test]
#[ignore = "nightly: cargo nextest run -p cpl-persist --test fuzz --run-ignored only"]
fn seeded_mutations_never_panic_long() {
    fuzz(1_000_000);
}

fn fuzz(rounds: u64) {
    let bytes = toy::write(&[0, 1, 2]).bytes;
    let payload = &bytes[HEADER_LEN..bytes.len() - 8];
    let mut loaded = 0;
    for seed in 1..=rounds {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let candidate = match rng.below(10) {
            0 => {
                let mut raw = bytes.clone();
                mutate(&mut rng, &mut raw);
                raw
            }
            _ => {
                let mut p = payload.to_vec();
                mutate(&mut rng, &mut p);
                toy::seal(&p)
            }
        };
        loaded += u64::from(load(&candidate).is_ok());
    }
    assert!(
        loaded > 0 || rounds < 100,
        "no mutant even opened: the mutator is too blunt"
    );
}
