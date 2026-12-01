//! A name's id. The declarations' table (`cpl_next_decls::sym::Syms`) turns text into one; every
//! layer after resolution names a member by it, never by its text.

/// A name's id: its text's [`hash`], so the same text has the same id in every answer, however
/// many names were interned before it or in what order (contracts/02-declarations.md, "Names").
/// It orders nothing: what reaches output sorts by text or place.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Sym(pub u64);

impl Sym {
    pub fn of(text: &str) -> Sym {
        Sym(hash(text.as_bytes()))
    }
}

/// SipHash-2-4 under a fixed key, the bytes 0 to 15: one specified function, the same on every
/// target and Rust version (decision 730).
pub fn hash(bytes: &[u8]) -> u64 {
    siphash24(0x0706050403020100, 0x0f0e0d0c0b0a0908, bytes)
}

fn siphash24(k0: u64, k1: u64, m: &[u8]) -> u64 {
    let mut v = [
        k0 ^ 0x736f6d6570736575,
        k1 ^ 0x646f72616e646f6d,
        k0 ^ 0x6c7967656e657261,
        k1 ^ 0x7465646279746573,
    ];
    let round = |v: &mut [u64; 4]| {
        v[0] = v[0].wrapping_add(v[1]);
        v[1] = v[1].rotate_left(13) ^ v[0];
        v[0] = v[0].rotate_left(32);
        v[2] = v[2].wrapping_add(v[3]);
        v[3] = v[3].rotate_left(16) ^ v[2];
        v[0] = v[0].wrapping_add(v[3]);
        v[3] = v[3].rotate_left(21) ^ v[0];
        v[2] = v[2].wrapping_add(v[1]);
        v[1] = v[1].rotate_left(17) ^ v[2];
        v[2] = v[2].rotate_left(32);
    };
    let word = |v: &mut [u64; 4], w: u64| {
        v[3] ^= w;
        round(v);
        round(v);
        v[0] ^= w;
    };
    let (chunks, rest) = m.as_chunks::<8>();
    for c in chunks {
        word(&mut v, u64::from_le_bytes(*c));
    }
    let mut last = [0u8; 8];
    last[..rest.len()].copy_from_slice(rest);
    last[7] = m.len() as u8;
    word(&mut v, u64::from_le_bytes(last));
    v[2] ^= 0xff;
    (0..4).for_each(|_| round(&mut v));
    v[0] ^ v[1] ^ v[2] ^ v[3]
}
