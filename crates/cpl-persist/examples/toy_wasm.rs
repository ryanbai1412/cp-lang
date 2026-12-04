//! The toy section (`tests/toy/mod.rs`) encoded on wasm32 with `--cfg cpl_export`:
//! `tests/toy.mjs` checks `toy_ok()` under Node. Bit 0: the payload equals the natively pinned
//! `WANT`; bit 1: so does the reverse insertion order; bit 2: it decodes back to the entries.
#[path = "../tests/toy/mod.rs"]
mod toy;

use cpl_persist::{open, Want};

#[no_mangle]
pub extern "C" fn toy_ok() -> u32 {
    let (forward, reverse) = (toy::write(&[0, 1, 2]), toy::write(&[2, 1, 0]));
    let want = Want {
        key: Some(toy::HEAD.key),
        lib_text_hash: toy::HEAD.lib_text_hash,
        budget: 1 << 20,
    };
    let decoded = (open(&forward.bytes, &want, toy::fnv).ok())
        .and_then(|a| {
            a.section::<std::sync::Arc<str>, toy::Item>("toy.items")
                .ok()
                .flatten()
        })
        .map(|d| d.entries);
    let mut sorted = toy::entries();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    u32::from(forward.payload() == toy::WANT)
        | u32::from(reverse.payload() == toy::WANT) << 1
        | u32::from(decoded == Some(sorted)) << 2
}
