//! The library-artifact codec (plan/next/design/std-artifact.md §7): [`Encode`] and [`Decode`]
//! over explicit contexts, the [`persist!`] macro beside each persisted type's definition, and
//! the artifact file a library's answers are written to and loaded from.
//!
//! Std only, with no workspace dependency, so every crate holding a persisted type can use it.
//! `Encode` exists natively and in a wasm32 build with `--cfg cpl_export`; shipped `cpl.wasm`
//! decodes only. Hashes (the key, the checksum) are the caller's: `StableHasher` lives above.
//!
//! - Integers are LEB128 varints (signed ones zigzagged), one encoding per value; `usize` is a
//!   `u64` that must fit `u32`, on encode and on decode alike. No floats, no hash maps.
//! - `Arc<str>` goes through the artifact's one string table, so sharing survives decode;
//!   other `Arc<T>` decode as copies, and [`EncodeCx::heap`]/[`DecodeCx::heap`] count what that
//!   costs.
//! - Decode is total: every length is checked against the bytes left before allocating, and
//!   nesting is capped at [`MAX_DEPTH`] heap indirections per value, by the encoder too.
mod cx;
mod file;
mod impls;
mod macros;

pub use cx::{Bad, DecodeCx, MAX_DEPTH};
#[cfg(any(not(target_arch = "wasm32"), cpl_export))]
pub use cx::{EncodeCx, Refused};
pub use file::{head, open, read_single, Artifact, Decoded, Head, Want, HEADER_LEN, MAGIC};
#[cfg(any(not(target_arch = "wasm32"), cpl_export))]
pub use file::{single, Writer, Written};

/// A value that writes itself to an artifact. Natively and in `cpl_export` wasm builds only.
#[cfg(any(not(target_arch = "wasm32"), cpl_export))]
pub trait Encode {
    fn encode(&self, cx: &mut EncodeCx);
}

/// A value that reads itself back from an artifact; never panics on any bytes.
pub trait Decode: Sized {
    fn decode(cx: &mut DecodeCx<'_>) -> Result<Self, Bad>;
}
