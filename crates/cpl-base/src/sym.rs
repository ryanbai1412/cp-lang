//! A name's id. The declarations' table (`cpl_items::sym::Syms`) turns text into one; every
//! layer after resolution names a member by it, never by its text.

/// A name's id: its text's [`hash`], so the same text has the same id in every answer, however
/// many names were interned before it or in what order (contracts/02-declarations.md, "Names").
/// It orders nothing: what reaches output sorts by text or place.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Sym(pub u64);
cpl_persist::persist!(Sym(hash));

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

/// A map keyed by names: a hash map in memory (a `Sym` is its own hash), written sorted by `Sym`
/// so one value has one encoding (std-artifact.md section 2). Anything that lists its entries
/// reads them `in_name_order`: the map's own order depends on how it was built.
#[derive(Clone, PartialEq, Debug)]
pub struct SymMap<V>(crate::ids::NoMap<Sym, V>);

impl<V> Default for SymMap<V> {
    fn default() -> Self {
        SymMap(Default::default())
    }
}

impl<V> std::ops::Deref for SymMap<V> {
    type Target = crate::ids::NoMap<Sym, V>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<V> std::ops::DerefMut for SymMap<V> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<V> FromIterator<(Sym, V)> for SymMap<V> {
    fn from_iter<I: IntoIterator<Item = (Sym, V)>>(it: I) -> Self {
        SymMap(it.into_iter().collect())
    }
}

impl<V> SymMap<V> {
    /// Every entry, sorted by `Sym`: one order for one map however it was built or loaded.
    pub fn in_name_order(&self) -> std::vec::IntoIter<(Sym, &V)> {
        let mut entries: Vec<_> = self.0.iter().map(|(k, v)| (*k, v)).collect();
        entries.sort_unstable_by_key(|(k, _)| k.0);
        entries.into_iter()
    }
}

impl<'a, V> IntoIterator for &'a SymMap<V> {
    type Item = (&'a Sym, &'a V);
    type IntoIter = std::collections::hash_map::Iter<'a, Sym, V>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

cpl_persist::__if_encode! {
    impl<V: cpl_persist::Encode> cpl_persist::Encode for SymMap<V> {
        fn encode(&self, cx: &mut cpl_persist::EncodeCx) {
            let entries = self.in_name_order();
            cx.sequence(entries.len(), |cx| {
                for (k, v) in entries {
                    k.encode(cx);
                    v.encode(cx);
                }
            });
            cx.heap((std::mem::size_of::<(Sym, V)>() * self.0.len()) as u64);
        }
    }
}

impl<V: cpl_persist::Decode> cpl_persist::Decode for SymMap<V> {
    fn decode(cx: &mut cpl_persist::DecodeCx<'_>) -> Result<Self, cpl_persist::Bad> {
        cx.sequence(|cx, n| {
            let mut map = crate::ids::NoMap::default();
            let mut last = None;
            for _ in 0..n {
                let k = Sym::decode(cx)?;
                if last.is_some_and(|l| l >= k.0) {
                    return Err(cx.bad("name keys not strictly ascending"));
                }
                last = Some(k.0);
                map.insert(k, V::decode(cx)?);
            }
            cx.heap((std::mem::size_of::<(Sym, V)>() * n) as u64);
            Ok(SymMap(map))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpl_persist::{Bad, Decode, Encode};

    #[test]
    fn a_maps_entries_come_in_name_order_however_it_was_built() {
        let up: SymMap<u64> = (0..200).map(|i| (Sym(i * 7919), i)).collect();
        let mut down = SymMap::default();
        down.reserve(4096);
        down.extend((0..200).rev().map(|i| (Sym(i * 7919), i)));
        assert!(up.iter().ne(down.iter()), "the maps' own orders differ");
        assert!(up.in_name_order().eq(down.in_name_order()));
        assert!(up.in_name_order().map(|(k, _)| k.0).is_sorted());
    }

    fn written<V: Encode + 'static>(v: V) -> Vec<u8> {
        cpl_persist::single(v).expect("encodes")
    }

    fn read<V: Decode>(bytes: &[u8]) -> Result<V, Bad> {
        Ok(cpl_persist::read_single(bytes)?.expect("holds a value"))
    }

    /// Ascending by `Sym` number: the order a `SymMap` is written in, derived without it.
    fn ascending(mut v: Vec<(Sym, u32)>) -> Vec<(Sym, u32)> {
        v.sort_by_key(|(s, _)| s.0);
        v
    }

    #[test]
    fn a_sym_map_writes_its_entries_ascending_whatever_their_insertion_order() {
        let entries: Vec<(Sym, u32)> = (0..64).map(|i| (Sym::of(&format!("n{i}")), i)).collect();
        let forward: SymMap<u32> = entries.iter().copied().collect();
        let backward: SymMap<u32> = entries.iter().rev().copied().collect();
        let want = written(ascending(entries));
        assert_eq!(written(forward.clone()), want);
        assert_eq!(written(backward), want);
        assert_eq!(read::<SymMap<u32>>(&want).expect("decodes"), forward);
        assert_eq!(
            written(SymMap::<u32>::default()),
            written(Vec::<(Sym, u32)>::new())
        );
    }

    #[test]
    fn a_sym_map_written_out_of_order_or_with_a_name_twice_is_refused() {
        let (x, y) = (Sym::of("x"), Sym::of("y"));
        let (lo, hi) = if x.0 < y.0 { (x, y) } else { (y, x) };
        let ok = read::<SymMap<u32>>(&written(vec![(lo, 1u32), (hi, 2)]));
        assert_eq!(ok.expect("ascending decodes").len(), 2);
        for bad in [vec![(hi, 1u32), (lo, 2)], vec![(lo, 1u32), (lo, 2)]] {
            assert!(read::<SymMap<u32>>(&written(bad)).is_err());
        }
    }
}
