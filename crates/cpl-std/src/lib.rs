//! Std as data: the text of every module of the source tree's `std/`, by module name, sorted
//! (`std.graph` is `std/graph.cp`). No compiler crate reads a std directory to build; the
//! driver puts these texts into a snapshot.

pub mod inventory;

/// Each std module's name and text, sorted by name.
pub const TEXTS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/std_texts.rs"));

/// The std this binary carries, as `scripts/next_std_hash.py` hashes a checkout's `std/`:
/// FNV-1a 64 over each module's name and text, each ended by a NUL, in name order. A script
/// that measures a checkout refuses a binary whose hash isn't that checkout's.
pub fn hash() -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for (m, t) in TEXTS {
        for b in m.bytes().chain([0]).chain(t.bytes()).chain([0]) {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn texts_are_sorted_and_hold_the_prelude() {
        assert!(super::TEXTS.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(super::TEXTS.iter().any(|(m, _)| *m == "std.prelude"));
    }
}
