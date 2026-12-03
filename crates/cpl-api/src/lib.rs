//! The one door from a tool to the compiler (plan/next/design/editor/core.md): a tool holds a
//! `Workspace`, asks a `Snapshot` at one revision, and gets plain data back. Positions are UTF-8
//! byte offsets into the file's text; [`LineIndex`] is the one converter to lines and columns.
mod line_index;
mod run;
mod workspace;
pub use cpl_diag::{codes, Diagnostic, FileId, Severity, Span};
pub use line_index::LineIndex;
pub use run::{Cancel, LimitKind, Limits, ProgramApi, RunEnd, RunInput, RunResult};
pub use workspace::{Change, Depth, FileApi, Revision, Snapshot, Workspace};
