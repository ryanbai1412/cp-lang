//! The one door from a tool to the compiler (plan/next/design/editor/core.md): a tool holds a
//! `Workspace`, asks a `Snapshot` at one revision, and gets plain data back. Positions are UTF-8
//! byte offsets into the file's text; [`LineIndex`] is the one converter to lines and columns.
mod line_index;
mod workspace;
pub use cpl_diag::{Diagnostic, FileId, Severity};
pub use line_index::LineIndex;
pub use workspace::{Change, Depth, FileApi, Revision, Snapshot, Workspace};
