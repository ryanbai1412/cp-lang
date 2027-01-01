//! Editor analysis over the driver's answers (plan/next/architecture.md, the year architecture,
//! 2): what the syntax says at a cursor, outline and folds, completion, signature help and
//! highlighting. The driver answers queries; this reads them for an editor. Tools reach it only
//! through `cpl-api`.
mod accumulations;
pub use accumulations::accumulations;
mod bindings;
mod imports;
pub use imports::redundant_imports;
mod overlap;
pub use overlap::{
    guarded_unwraps, index_only_loops, overlapping_assignments, positional_slice_reads,
};
mod call;
mod card;
mod complete;
mod cursor;
mod highlight;
mod outline;
pub mod plain;
mod signature;

pub use bindings::{
    declared_lints, header_tests, lint_settings, repeated_literals, shadows, unchanged_vars,
    unread_fields, LintSetting,
};
pub use call::{call_at, call_signature, free_folds, repeated_labels, CallAt, CallHead, ParamAt};
pub use card::{
    card, shown_card, Card, CardField, CardFields, CardMembers, CardMethod, CardParam, Fact,
    Related,
};
pub use complete::{complete, Completion, CompletionKind, Completions, MAX_ITEMS};
pub use cpl_driver::host::Foreign;
pub use cursor::{
    after_name, bare_name_at, size_generics, type_args_at, type_at, value_may_start, Follows, Tree,
    TypeAt, TypeSlot,
};
pub use highlight::{highlights, inlay_hints, Highlight, TokenKind, TokenMods};
pub use outline::{folds, outline};
pub use signature::{help, Signature, SignatureHelp};
