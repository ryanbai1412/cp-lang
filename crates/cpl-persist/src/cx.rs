//! The two contexts every value encodes through and decodes from: varints, lengths, strings,
//! nesting and the heap count, each written once here so the rules stay symmetric.
#[cfg(any(not(target_arch = "wasm32"), cpl_export))]
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The most heap indirections (`Box`, `Vec`, `BTreeMap`, `Arc`) one value nests; the decoder
/// rejects a deeper value and the encoder refuses to write one.
pub const MAX_DEPTH: u32 = 64;

/// Why bytes are not a loadable artifact. Any of these means "load nothing" (§7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bad {
    /// Fewer bytes than a header and a checksum.
    Short,
    Magic,
    Key {
        found: u64,
    },
    TextHash {
        found: u64,
    },
    /// `payload_len` disagrees with the bytes actually there.
    Length {
        payload_len: u64,
        actual: u64,
    },
    /// `payload_len` is at least four times the caller's budget.
    OverBudget {
        payload_len: u64,
        budget: u64,
    },
    Checksum,
    /// The payload breaks the format at byte `at` of the file.
    Malformed {
        what: &'static str,
        at: usize,
    },
}

/// Why a value cannot be written; the writer reports the first.
#[cfg(any(not(target_arch = "wasm32"), cpl_export))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Nesting past [`MAX_DEPTH`].
    TooDeep,
    /// A `usize` (or a length) over `u32::MAX`, which a wasm32 reader could not hold.
    Wide(u64),
    /// A sequence whose elements take fewer bytes than its length, which the decoder's
    /// length-versus-remaining rule would reject.
    ZeroWidth,
    /// More than `u32::MAX` distinct strings.
    Strings,
    /// Two entries of this section with equal keys.
    SameKey(String),
    /// Two sections of this name.
    SameSection(String),
}

#[cfg(any(not(target_arch = "wasm32"), cpl_export))]
#[derive(Default)]
struct Table {
    index: BTreeMap<Arc<str>, u32>,
    strings: Vec<Arc<str>>,
}

/// Where values write themselves. A writer's context numbers each distinct string in first-use
/// order; a sort-key context writes strings inline, so keys order by content (§7).
#[cfg(any(not(target_arch = "wasm32"), cpl_export))]
pub struct EncodeCx {
    out: Vec<u8>,
    table: Option<Table>,
    depth: u32,
    refused: Option<Refused>,
    heap: u64,
    shared: BTreeSet<usize>,
}

#[cfg(any(not(target_arch = "wasm32"), cpl_export))]
impl EncodeCx {
    pub(crate) fn tabled() -> Self {
        Self::with(Some(Table::default()))
    }

    pub(crate) fn inline() -> Self {
        Self::with(None)
    }

    fn with(table: Option<Table>) -> Self {
        let (out, depth, refused, heap, shared) = (Vec::new(), 0, None, 0, BTreeSet::new());
        Self {
            out,
            table,
            depth,
            refused,
            heap,
            shared,
        }
    }

    pub fn byte(&mut self, b: u8) {
        self.out.push(b);
    }

    pub fn u64(&mut self, mut v: u64) {
        while v >= 0x80 {
            self.out.push(v as u8 | 0x80);
            v >>= 7;
        }
        self.out.push(v as u8);
    }

    /// A `usize` value or length: a `u64` that must fit `u32`.
    pub fn usize(&mut self, n: usize) {
        match u32::try_from(n) {
            Ok(n) => self.u64(u64::from(n)),
            Err(_) => self.refuse(Refused::Wide(n as u64)),
        }
    }

    pub fn variant(&mut self, index: u32) {
        self.u64(u64::from(index));
    }

    /// A string written in place: its length, then its UTF-8.
    pub fn str(&mut self, s: &str) {
        self.usize(s.len());
        self.out.extend_from_slice(s.as_bytes());
    }

    /// A string through the table: its first-use number, or inline in a sort key.
    pub fn shared_str(&mut self, s: &Arc<str>) {
        let fresh = self.shared.insert(Arc::as_ptr(s) as *const u8 as usize);
        if fresh {
            self.heap(crate::impls::ARC_HEADER + s.len() as u64);
        }
        let Some(table) = &mut self.table else {
            return self.str(s);
        };
        let next = table.strings.len();
        let index = match table.index.get(s) {
            Some(&i) => Ok(i),
            None => u32::try_from(next).inspect(|&i| {
                table.index.insert(s.clone(), i);
                table.strings.push(s.clone());
            }),
        };
        match index {
            Ok(i) => self.u64(u64::from(i)),
            Err(_) => self.refuse(Refused::Strings),
        }
    }

    /// One heap indirection around `f`; past [`MAX_DEPTH`] it refuses instead.
    pub fn nested(&mut self, f: impl FnOnce(&mut Self)) {
        if self.depth >= MAX_DEPTH {
            return self.refuse(Refused::TooDeep);
        }
        self.depth += 1;
        f(self);
        self.depth -= 1;
    }

    /// A nested sequence of `n` elements that `f` writes, after its length.
    pub fn sequence(&mut self, n: usize, f: impl FnOnce(&mut Self)) {
        self.nested(|cx| {
            cx.usize(n);
            let start = cx.out.len();
            f(cx);
            if cx.out.len() - start < n {
                cx.refuse(Refused::ZeroWidth);
            }
        });
    }

    /// Counts `bytes` of heap the computed value holds.
    pub fn heap(&mut self, bytes: u64) {
        self.heap += bytes;
    }

    /// Writes the `Arc` allocation at `ptr` with `f`, counting its heap (`bytes`) only the
    /// first time the walk meets that allocation.
    pub fn shared<T: ?Sized>(&mut self, ptr: *const T, bytes: u64, f: impl FnOnce(&mut Self)) {
        let fresh = self.shared.insert(ptr as *const u8 as usize);
        let heap = self.heap;
        self.heap(bytes);
        f(self);
        if !fresh {
            self.heap = heap;
        }
    }

    /// Marks the value unwritable; the writer reports the first refusal.
    pub fn refuse(&mut self, why: Refused) {
        self.refused.get_or_insert(why);
    }

    pub(crate) fn take(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.out)
    }

    pub(crate) fn refused(&self) -> Option<&Refused> {
        self.refused.as_ref()
    }

    /// The table's strings in number order, and the heap counted.
    pub(crate) fn finish(self) -> (Vec<Arc<str>>, u64) {
        (self.table.unwrap_or_default().strings, self.heap)
    }
}

/// Where values read themselves from: one section's bytes and the artifact's string table.
pub struct DecodeCx<'a> {
    bytes: &'a [u8],
    at: usize,
    base: usize,
    strings: &'a [Arc<str>],
    depth: u32,
    heap: u64,
}

impl<'a> DecodeCx<'a> {
    /// `bytes` starts at byte `base` of the file, for error offsets.
    pub(crate) fn new(bytes: &'a [u8], base: usize, strings: &'a [Arc<str>]) -> Self {
        let (at, depth, heap) = (0, 0, 0);
        Self {
            bytes,
            at,
            base,
            strings,
            depth,
            heap,
        }
    }

    /// A [`Bad::Malformed`] at the current byte.
    pub fn bad(&self, what: &'static str) -> Bad {
        let at = self.base + self.at;
        Bad::Malformed { what, at }
    }

    pub fn remaining(&self) -> usize {
        self.bytes.len() - self.at
    }

    pub fn byte(&mut self) -> Result<u8, Bad> {
        let b = *self
            .bytes
            .get(self.at)
            .ok_or_else(|| self.bad("truncated"))?;
        self.at += 1;
        Ok(b)
    }

    /// A varint in its one shortest form.
    pub fn u64(&mut self) -> Result<u64, Bad> {
        let mut v = 0;
        for i in 0..10 {
            let b = self.byte()?;
            if i == 9 && b > 1 {
                return Err(self.bad("varint over 64 bits"));
            }
            v |= u64::from(b & 0x7f) << (7 * i);
            if b < 0x80 {
                return match b == 0 && i > 0 {
                    true => Err(self.bad("varint not in shortest form")),
                    false => Ok(v),
                };
            }
        }
        Err(self.bad("varint over 64 bits"))
    }

    pub fn usize(&mut self) -> Result<usize, Bad> {
        let n = self.u64()?;
        u32::try_from(n)
            .map(|n| n as usize)
            .map_err(|_| self.bad("usize over u32"))
    }

    /// A length, which never exceeds the bytes left: checked before anything is allocated.
    pub fn length(&mut self) -> Result<usize, Bad> {
        let n = self.usize()?;
        match n <= self.remaining() {
            true => Ok(n),
            false => Err(self.bad("length past the end")),
        }
    }

    /// The next `n` bytes and the file offset they start at.
    pub(crate) fn take(&mut self, n: usize) -> Result<(&'a [u8], usize), Bad> {
        if n > self.remaining() {
            return Err(self.bad("length past the end"));
        }
        let start = self.at;
        self.at += n;
        Ok((&self.bytes[start..self.at], self.base + start))
    }

    pub fn variant(&mut self) -> Result<u32, Bad> {
        let i = self.u64()?;
        u32::try_from(i).map_err(|_| self.bad("variant over u32"))
    }

    pub fn str(&mut self) -> Result<&'a str, Bad> {
        let n = self.length()?;
        let bytes = &self.bytes[self.at..self.at + n];
        let s = std::str::from_utf8(bytes).map_err(|_| self.bad("string not UTF-8"))?;
        self.at += n;
        Ok(s)
    }

    pub fn shared_str(&mut self) -> Result<Arc<str>, Bad> {
        let i = self.usize()?;
        let s = self
            .strings
            .get(i)
            .ok_or_else(|| self.bad("string number past the table"))?;
        Ok(s.clone())
    }

    /// One heap indirection around `f`; past [`MAX_DEPTH`] the value is malformed.
    pub fn nested<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T, Bad>) -> Result<T, Bad> {
        if self.depth >= MAX_DEPTH {
            return Err(self.bad("nested past MAX_DEPTH"));
        }
        self.depth += 1;
        let v = f(self);
        self.depth -= 1;
        v
    }

    /// A nested sequence: `f` reads as many elements as the checked length says.
    pub fn sequence<T>(
        &mut self,
        f: impl FnOnce(&mut Self, usize) -> Result<T, Bad>,
    ) -> Result<T, Bad> {
        self.nested(|cx| {
            let n = cx.length()?;
            f(cx, n)
        })
    }

    /// Counts `bytes` of heap the decoded value holds.
    pub fn heap(&mut self, bytes: u64) {
        self.heap += bytes;
    }

    pub(crate) fn heap_total(&self) -> u64 {
        self.heap
    }

    /// Fails unless every byte was read.
    pub(crate) fn done(&self) -> Result<(), Bad> {
        if self.remaining() > 0 {
            return Err(self.bad("trailing bytes"));
        }
        Ok(())
    }
}
