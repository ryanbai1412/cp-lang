//! The one table that turns a name's text into an id. Every table after it is keyed by `Sym`,
//! so a lookup that starts from text asks here first.
use std::collections::HashMap;
use std::sync::Arc;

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

/// Every name the declarations intern, by id.
#[derive(Default, Clone, PartialEq, Debug)]
pub struct Syms {
    texts: Arc<HashMap<Sym, Arc<str>>>,
}

impl Syms {
    pub fn intern(&mut self, text: &str) -> Sym {
        self.intern_as(text, Sym::of(text))
    }
    /// Interns `text` as `s`. Two texts with one id are an internal error, never a program's.
    fn intern_as(&mut self, text: &str, s: Sym) -> Sym {
        match self.texts.get(&s) {
            Some(t) => {
                collided(t, text, s);
            }
            None => {
                Arc::make_mut(&mut self.texts).insert(s, text.into());
            }
        }
        s
    }
    /// Every name of `other` interned here too.
    pub fn join(&mut self, other: &Syms) {
        for (s, t) in other.texts.iter() {
            self.intern_as(t, *s);
        }
    }
    /// The names interned, sorted by text.
    pub fn texts(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self.texts.values().map(|t| &**t).collect();
        out.sort_unstable();
        out
    }
    /// How many names are interned.
    pub fn len(&self) -> usize {
        self.texts.len()
    }
    pub fn is_empty(&self) -> bool {
        self.texts.is_empty()
    }
    /// The id of a name some declaration gave, or `None` when none did.
    pub fn get(&self, text: &str) -> Option<Sym> {
        let s = Sym::of(text);
        (self.texts.get(&s)).map(|t| collided(t, text, s))
    }
    /// The text of `s`, when it is one of these names.
    pub fn find(&self, s: Sym) -> Option<&str> {
        self.texts.get(&s).map(|t| &**t)
    }
    pub fn text(&self, s: Sym) -> &str {
        &self.texts[&s]
    }
}

/// `s`, the id `had` was interned as, checked to be `text`'s: two texts hashed to one id stop
/// the compiler as an internal error (decision 730).
pub fn collided(had: &str, text: &str, s: Sym) -> Sym {
    assert!(
        had == text,
        "internal error: names `{had}` and `{text}` hash to one id {s:?} (decision 730)"
    );
    s
}

/// Where a type's names find their ids: the declarations', and in a body also its own names,
/// such as a domain it declares.
pub trait SymLookup {
    fn get(&self, text: &str) -> Option<Sym>;
    fn text(&self, s: Sym) -> &str;
}

impl SymLookup for Syms {
    fn get(&self, text: &str) -> Option<Sym> {
        Syms::get(self, text)
    }
    fn text(&self, s: Sym) -> &str {
        Syms::text(self, s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_is_siphash_2_4_under_the_reference_key() {
        // The reference implementation's vectors: key 00..0f, messages 00, 00 01, ...
        assert_eq!(hash(b""), 0x726fdb47dd0e0e31);
        assert_eq!(hash(&[0]), 0x74f839c593dc67fd);
        assert_eq!(hash(&(0..8).collect::<Vec<u8>>()), 0x93f5f5799a932462);
        assert_eq!(hash(&(0..15).collect::<Vec<u8>>()), 0xa129ca6149be45e5);
    }

    #[test]
    fn a_name_has_its_id_whatever_was_interned_before() {
        let (mut a, mut b) = (Syms::default(), Syms::default());
        let xs = a.intern("x");
        a.intern("y");
        b.intern("y");
        assert_eq!(b.intern("x"), xs);
        assert!(a == b);
    }

    #[test]
    #[should_panic(expected = "internal error: names `a` and `b` hash to one id")]
    fn two_names_with_one_id_are_an_internal_error() {
        let mut syms = Syms::default();
        syms.intern_as("a", Sym(7));
        syms.intern_as("b", Sym(7));
    }
}
