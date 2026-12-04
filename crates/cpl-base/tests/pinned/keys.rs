//! Keys whose `StableHasher` numbers are pinned: a struct, an enum and a `Vec`, which between
//! them write strings, `u32`s, an enum discriminant (`isize`) and slice lengths (`usize`). The
//! native test and the wasm32 build (`examples/pinned_wasm.rs`) both compare against `WANT`,
//! so a target that numbers a key differently fails (std-artifact.md §5).
use cpl_base::ids::{DeclKey, ItemId, ItemNo, ItemPath};
use cpl_diag::FileId;

/// Each key's name and its number under salt 0.
pub const WANT: [(&str, u64); 3] = [
    ("struct", 0x4aa0_f46b_630d_0690),
    ("enum", 0x629d_b948_63bf_ef60),
    ("vec", 0x7b34_1c31_83f6_4dc8),
];

fn item() -> ItemId {
    ItemId {
        module: "std.graph".into(),
        name: "dfs".into(),
        nth: 2,
        file: FileId::new("std/graph.cp"),
    }
}

/// Each key's number now, in `WANT`'s order.
pub fn got() -> [u64; 3] {
    let field = DeclKey::Field {
        owner: ItemPath::new("std.seq", "Span", None),
        name: "start".into(),
    };
    let list = vec![item(), item(), item()];
    [
        ItemNo::of_key(0, &item()).0,
        ItemNo::of_key(0, &field).0,
        ItemNo::of_key(0, &list).0,
    ]
}
