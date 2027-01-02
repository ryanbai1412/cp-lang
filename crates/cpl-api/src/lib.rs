//! The one door from a tool to the compiler (plan/next/design/editor/core.md): a tool holds a
//! `Workspace`, asks a `Snapshot` at one revision, and gets plain data back. Positions are UTF-8
//! byte offsets into the file's text; [`LineIndex`] is the one converter to lines and columns.
mod cpp;
pub mod dev;
mod diff;
mod render;
mod run;
mod stress;
pub use stress::{StressAction, StressResult, StressRoles, StressStep};
pub mod wire;
mod workspace;
pub use cpl_db::db::Cancelled;
pub use cpl_diag::registry::{page as code_page, unbuilt, unnecessary};
pub use cpl_driver::host::{DocArgument, DocItem, DocLink, DocModule, Example, Facts};

/// An answer, or `Cancelled` when a newer revision of the workspace was applied first.
pub type Answer<T> = Result<T, Cancelled>;

/// The rows of `spec/lib/inventory.md`, the alias table `cpl doc` reads.
pub fn inventory_rows() -> Vec<cpl_driver::host::InventoryRow> {
    cpl_driver::host::inventory_rows()
}
pub use cpl_diag::{codes, Code, Diagnostic, FileId, LineIndex, Severity, Span};
/// Diagnostics as `cpl check` prints them.
pub use render::{render_all as render_diagnostics, would_reformat};

/// `diags` on `text` as `cpl check --json` writes them, one object each (Rcli.2).
pub fn diagnostics_json(diags: &[Diagnostic], text: &str) -> Vec<cpl_json::Value> {
    let lines = cpl_diag::LineIndex::new(text);
    (diags.iter())
        .map(|d| cpl_json::Value::Object(cpl_diag::json::diagnostic(d, &lines)))
        .collect()
}
pub use cpl_base::tool::{Fold, FoldKind, OutlineItem, SymbolKind, ANALYSIS_STACK};
pub use cpl_driver::host::{DeclKey, ItemPath};
pub use cpl_driver::trace::{RunEvent, RunEventKind};
pub use cpl_fmt::{FormatError, Style, StyleError};
pub use cpl_ide::{
    card, Card, CardField, CardFields, CardMembers, CardMethod, CardParam, Fact, Related,
};
pub use cpl_ide::{Completion, CompletionKind, Completions, Foreign, MAX_ITEMS};
pub use cpl_ide::{Highlight, TokenKind, TokenMods};
pub use cpl_ide::{Signature, SignatureHelp};
pub use cpl_judge::resolve as resolve_judge;
pub use cpp::{judge_of, CppFile, Fit, JudgeChecks, JudgeProfile};
pub use run::{
    Cancel, CaseSpan, LimitKind, Limits, PreparedRun, ProgramApi, RunEnd, RunInput, RunRecording,
    RunResult, RunSpans,
};
pub use wire::{Wire, WireError, SCHEMA};
pub use workspace::{
    format_file, Change, Config, DeclRef, Depth, Edit, FileApi, Hover, RenameError, Revision,
    Snapshot, StdSource, Use, UseKind, Workspace,
};
