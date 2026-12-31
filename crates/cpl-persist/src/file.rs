//! The artifact file (§7): `"CPLA" | key: u64 | lib_text_hash: u64 | payload_len: u64 |
//! payload | checksum: u64`, integers little-endian. The payload is the string table (a count,
//! then each string) and the sections in name order (a count, then each section's name, byte
//! length, entry count and entries). The caller hashes: the checksum covers every byte before it.
use crate::cx::DecodeCx;
#[cfg(any(not(target_arch = "wasm32"), cpl_export))]
use crate::cx::{EncodeCx, Refused};
use crate::impls::{bytes_of, ARC_HEADER, PREALLOC};
#[cfg(any(not(target_arch = "wasm32"), cpl_export))]
use crate::Encode;
use crate::{Bad, Decode};
use std::collections::BTreeMap;
use std::sync::Arc;

pub const MAGIC: [u8; 4] = *b"CPLA";

/// The bytes before the payload: the magic, the key, the text hash and `payload_len`.
pub const HEADER_LEN: usize = 28;

const CHECKSUM_LEN: usize = 8;

/// What the header says the artifact answers for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Head {
    pub key: u64,
    pub lib_text_hash: u64,
}

/// What the loader expects. `key` is `None` when the key is derived from the artifact's own
/// read section, in which case the caller compares [`Artifact::head`] once it has decoded that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Want {
    pub key: Option<u64>,
    pub lib_text_hash: u64,
    /// The size budget; a payload of four times this or more is rejected unread.
    pub budget: u64,
}

#[cfg(any(not(target_arch = "wasm32"), cpl_export))]
struct Entry {
    key: Vec<u8>,
    write: Box<dyn Fn(&mut EncodeCx)>,
}

#[cfg(any(not(target_arch = "wasm32"), cpl_export))]
struct Section {
    entries: Vec<Entry>,
    entry_bytes: u64,
}

/// Collects sections, then writes them as one artifact. Bytes depend only on the entries, not
/// the order sections or entries were added in.
#[cfg(any(not(target_arch = "wasm32"), cpl_export))]
#[derive(Default)]
pub struct Writer {
    sections: BTreeMap<String, Section>,
    refused: Option<Refused>,
}

/// A written artifact and the heap its values held when computed: compare with the decoded
/// [`Artifact::strings_heap`] plus each [`Decoded::heap`] to see what decoding duplicates.
#[cfg(any(not(target_arch = "wasm32"), cpl_export))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub bytes: Vec<u8>,
    pub computed_heap: u64,
}

#[cfg(any(not(target_arch = "wasm32"), cpl_export))]
impl Written {
    pub fn payload(&self) -> &[u8] {
        &self.bytes[HEADER_LEN..self.bytes.len() - CHECKSUM_LEN]
    }
}

#[cfg(any(not(target_arch = "wasm32"), cpl_export))]
impl Writer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds section `name`, its entries ordered by key encoded with strings inline.
    pub fn section<K, V>(&mut self, name: &str, entries: Vec<(K, V)>)
    where
        K: Encode + 'static,
        V: Encode + 'static,
    {
        if self.sections.contains_key(name) {
            return self.refuse(Refused::SameSection(name.to_owned()));
        }
        let mut list = Vec::with_capacity(entries.len());
        for (k, v) in entries {
            let mut cx = EncodeCx::inline();
            k.encode(&mut cx);
            if let Some(why) = cx.refused() {
                self.refuse(why.clone());
            }
            let write = Box::new(move |cx: &mut EncodeCx| {
                k.encode(cx);
                v.encode(cx);
            });
            list.push(Entry {
                key: cx.take(),
                write,
            });
        }
        list.sort_by(|a, b| a.key.cmp(&b.key));
        if list.windows(2).any(|w| w[0].key == w[1].key) {
            self.refuse(Refused::SameKey(name.to_owned()));
        }
        let entry_bytes = bytes_of::<(K, V)>(1);
        (self.sections).insert(
            name.to_owned(),
            Section {
                entries: list,
                entry_bytes,
            },
        );
    }

    fn refuse(&mut self, why: Refused) {
        self.refused.get_or_insert(why);
    }

    /// The artifact's bytes, `checksum` hashing everything before the checksum; or why some
    /// value cannot be written.
    pub fn finish(
        self,
        head: Head,
        checksum: impl FnOnce(&[u8]) -> u64,
    ) -> Result<Written, Refused> {
        if let Some(why) = self.refused {
            return Err(why);
        }
        let mut cx = EncodeCx::tabled();
        cx.usize(self.sections.len());
        let mut body = cx.take();
        for (name, section) in &self.sections {
            let n = section.entries.len();
            cx.usize(n);
            let count = cx.take();
            section.entries.iter().for_each(|e| (e.write)(&mut cx));
            cx.heap(section.entry_bytes * n as u64);
            let entries = cx.take();
            if entries.len() < n {
                cx.refuse(Refused::ZeroWidth);
            }
            cx.str(name);
            cx.usize(count.len() + entries.len());
            body.extend(cx.take().into_iter().chain(count).chain(entries));
        }
        if let Some(why) = cx.refused() {
            return Err(why.clone());
        }
        let (strings, computed_heap) = cx.finish();
        let mut table = EncodeCx::inline();
        table.usize(strings.len());
        strings.iter().for_each(|s| table.str(s));
        let payload: Vec<u8> = table.take().into_iter().chain(body).collect();
        let mut bytes = Vec::with_capacity(HEADER_LEN + payload.len() + CHECKSUM_LEN);
        bytes.extend(MAGIC);
        bytes.extend(head.key.to_le_bytes());
        bytes.extend(head.lib_text_hash.to_le_bytes());
        bytes.extend((payload.len() as u64).to_le_bytes());
        bytes.extend(payload);
        bytes.extend(checksum(&bytes).to_le_bytes());
        Ok(Written {
            bytes,
            computed_heap,
        })
    }
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    let mut word = [0; 8];
    word.copy_from_slice(&bytes[at..at + 8]);
    u64::from_le_bytes(word)
}

/// The header of `bytes`, checking only the length and the magic.
pub fn head(bytes: &[u8]) -> Result<Head, Bad> {
    if bytes.len() < HEADER_LEN + CHECKSUM_LEN {
        return Err(Bad::Short);
    }
    if bytes[..4] != MAGIC {
        return Err(Bad::Magic);
    }
    let (key, lib_text_hash) = (u64_at(bytes, 4), u64_at(bytes, 12));
    Ok(Head { key, lib_text_hash })
}

/// An artifact whose header, checksum and framing checked out; sections decode on demand.
#[derive(Debug)]
pub struct Artifact<'a> {
    head: Head,
    strings: Vec<Arc<str>>,
    sections: BTreeMap<&'a str, (&'a [u8], usize)>,
    strings_heap: u64,
}

/// One decoded section and the heap its values hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded<K, V> {
    pub entries: Vec<(K, V)>,
    pub heap: u64,
}

/// Checks `bytes` against `want` and `checksum` (the caller's hash of everything before the
/// checksum), then the payload's framing: the string table and each section's name and length.
pub fn open<'a>(
    bytes: &'a [u8],
    want: &Want,
    checksum: impl FnOnce(&[u8]) -> u64,
) -> Result<Artifact<'a>, Bad> {
    let head = head(bytes)?;
    if want.key.is_some_and(|k| k != head.key) {
        return Err(Bad::Key { found: head.key });
    }
    if head.lib_text_hash != want.lib_text_hash {
        return Err(Bad::TextHash {
            found: head.lib_text_hash,
        });
    }
    let payload_len = u64_at(bytes, 20);
    let actual = (bytes.len() - HEADER_LEN - CHECKSUM_LEN) as u64;
    if payload_len != actual {
        return Err(Bad::Length {
            payload_len,
            actual,
        });
    }
    if payload_len >= want.budget.saturating_mul(4) {
        return Err(Bad::OverBudget {
            payload_len,
            budget: want.budget,
        });
    }
    let sealed = bytes.len() - CHECKSUM_LEN;
    if checksum(&bytes[..sealed]) != u64_at(bytes, sealed) {
        return Err(Bad::Checksum);
    }
    let mut cx = DecodeCx::new(&bytes[HEADER_LEN..sealed], HEADER_LEN, &[]);
    let n = cx.length()?;
    let mut strings = Vec::with_capacity(n.min(PREALLOC / size_of::<Arc<str>>()));
    let mut strings_heap = 0;
    for _ in 0..n {
        let s = cx.str()?;
        strings_heap += ARC_HEADER + s.len() as u64;
        strings.push(Arc::from(s));
    }
    let mut sections = BTreeMap::new();
    for _ in 0..cx.length()? {
        let name = cx.str()?;
        if sections
            .last_key_value()
            .is_some_and(|(last, _)| last >= &name)
        {
            return Err(cx.bad("section names not strictly ascending"));
        }
        let len = cx.length()?;
        sections.insert(name, cx.take(len)?);
    }
    cx.done()?;
    Ok(Artifact {
        head,
        strings,
        sections,
        strings_heap,
    })
}

impl<'a> Artifact<'a> {
    pub fn head(&self) -> Head {
        self.head
    }

    pub fn names(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.sections.keys().copied()
    }

    /// The heap the decoded string table holds: each distinct string once.
    pub fn strings_heap(&self) -> u64 {
        self.strings_heap
    }

    /// Section `name` decoded as `(K, V)` entries, or `None` if the artifact has no such section.
    pub fn section<K: Decode, V: Decode>(&self, name: &str) -> Result<Option<Decoded<K, V>>, Bad> {
        let Some(&(bytes, base)) = self.sections.get(name) else {
            return Ok(None);
        };
        let mut cx = DecodeCx::new(bytes, base, &self.strings);
        let n = cx.length()?;
        let mut entries = Vec::with_capacity(n.min(PREALLOC / size_of::<(K, V)>().max(1)));
        for _ in 0..n {
            entries.push((K::decode(&mut cx)?, V::decode(&mut cx)?));
        }
        cx.heap(bytes_of::<(K, V)>(n));
        cx.done()?;
        let heap = cx.heap_total();
        Ok(Some(Decoded { entries, heap }))
    }
}

/// The head [`single`] writes and [`read_single`] wants.
const SINGLE: Head = Head {
    key: 1,
    lib_text_hash: 2,
};

/// `v` written alone, as section `"v"` of an artifact with a zero checksum: the round trip a
/// persisted type's own tests run through the real file.
#[cfg(any(not(target_arch = "wasm32"), cpl_export))]
pub fn single<V: Encode + 'static>(v: V) -> Result<Vec<u8>, Refused> {
    let mut w = Writer::new();
    w.section("v", vec![((), v)]);
    Ok(w.finish(SINGLE, |_| 0)?.bytes)
}

/// The value [`single`] wrote; `None` when the bytes are an artifact without one.
pub fn read_single<V: Decode>(bytes: &[u8]) -> Result<Option<V>, Bad> {
    let want = Want {
        key: Some(SINGLE.key),
        lib_text_hash: SINGLE.lib_text_hash,
        budget: 1 << 20,
    };
    let got = open(bytes, &want, |_| 0)?.section::<(), V>("v")?;
    Ok(got.and_then(|d| d.entries.into_iter().next().map(|(_, v)| v)))
}
