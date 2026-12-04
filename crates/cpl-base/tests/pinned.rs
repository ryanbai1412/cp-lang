//! `StableHasher` numbers are pinned natively; `examples/pinned_wasm.rs` pins the same on wasm32.
#[path = "pinned/keys.rs"]
mod keys;

#[test]
fn stable_numbers_are_pinned() {
    let got = keys::got();
    let want = keys::WANT.map(|(_, n)| n);
    assert_eq!(
        got,
        want,
        "got {got:#x?} for {:?}",
        keys::WANT.map(|(k, _)| k)
    );
}
