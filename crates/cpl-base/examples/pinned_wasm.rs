//! The pinned `StableHasher` numbers (`tests/pinned/keys.rs`) as a wasm32 module:
//! `tests/pinned.mjs` checks each `pinned_got(i)` against `pinned_want(i)` under Node.
#[path = "../tests/pinned/keys.rs"]
mod keys;

#[no_mangle]
pub extern "C" fn pinned_len() -> u32 {
    keys::WANT.len() as u32
}

#[no_mangle]
pub extern "C" fn pinned_got(i: u32) -> u64 {
    keys::got()[i as usize]
}

#[no_mangle]
pub extern "C" fn pinned_want(i: u32) -> u64 {
    keys::WANT[i as usize].1
}
