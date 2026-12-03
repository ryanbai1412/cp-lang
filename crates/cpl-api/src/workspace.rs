//! The workspace, its revisions and the snapshots tools ask (core.md §3).
use crate::{LineIndex, ProgramApi};
use cpl_base::tool::{Fold, OutlineItem};
use cpl_diag::{Diagnostic, FileId, Span};
use cpl_driver::facade::{Session, World};
use cpl_driver::Stage;
use cpl_fmt::{FormatError, Style};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

/// How many changes a workspace has taken: each `apply` makes one more.
pub type Revision = u64;

/// One change to a workspace's inputs.
#[non_exhaustive]
#[derive(Clone, Debug)]
pub enum Change {
    SetText { file: FileId, text: Arc<str> },
    Remove { file: FileId },
}

/// How far `FileApi::diagnostics` checks (features/diagnostics.md 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    /// What the parser rejects.
    Syntax,
    /// Every layer through ownership checking.
    Full,
}

/// The files a tool edits and the compiler's answers on them, kept warm across edits.
pub struct Workspace {
    session: Session,
    files: BTreeMap<FileId, Arc<str>>,
    revision: Revision,
}

impl Workspace {
    /// No files; nothing outside the workspace is read (the browser's world).
    pub fn closed() -> Workspace {
        Workspace {
            session: Session::open(cpl_driver::facade::Snapshot::new(World::Closed)),
            files: BTreeMap::new(),
            revision: 0,
        }
    }

    /// No files yet; a `use` reads the folders `cp.toml` and `lib.toml` name, on disk (the CLI's
    /// world).
    pub fn disk() -> Workspace {
        Workspace {
            session: Session::open(cpl_driver::facade::Snapshot::new(World::Disk)),
            files: BTreeMap::new(),
            revision: 0,
        }
    }

    /// Applies `changes` in order, as one revision.
    pub fn apply(&mut self, changes: Vec<Change>) -> Revision {
        let mut held = self.session.snapshot().clone();
        for c in changes {
            match c {
                Change::SetText { file, text } => {
                    held = held.with_file(file.path(), &*text);
                    self.files.insert(file, text);
                }
                Change::Remove { file } => {
                    held = held.without_file(&file);
                    self.files.remove(&file);
                }
            }
        }
        self.session = self.session.at(held);
        self.revision += 1;
        self.revision
    }

    /// The workspace as it is now; later changes do not reach it.
    pub fn snapshot(&self) -> Snapshot {
        Snapshot(Arc::new(Held {
            session: self.session.at(self.session.snapshot().clone()),
            files: self.files.clone(),
            revision: self.revision,
            lines: self
                .files
                .keys()
                .map(|f| (f.clone(), OnceLock::new()))
                .collect(),
        }))
    }
}

/// The workspace at one revision: every answer from it is of that revision.
#[derive(Clone)]
pub struct Snapshot(Arc<Held>);

struct Held {
    session: Session,
    files: BTreeMap<FileId, Arc<str>>,
    revision: Revision,
    lines: BTreeMap<FileId, OnceLock<LineIndex>>,
}

impl Snapshot {
    pub fn revision(&self) -> Revision {
        self.0.revision
    }

    /// `root` built as a program, or the diagnostics that stop it, sorted like `diagnostics`.
    pub fn program(&self, root: &FileId) -> Result<ProgramApi, Vec<Diagnostic>> {
        let entry = cpl_base::build::Entry::Program;
        match self.0.session.program(root.path(), &entry) {
            Ok(program) => Ok(ProgramApi {
                program,
                root: root.clone(),
            }),
            Err(diags) => {
                let mut out: Vec<Diagnostic> = diags.iter().map(|d| d.diagnostic()).collect();
                out.sort_by_key(|d| (d.span.start, d.code.0));
                out.dedup();
                Err(out)
            }
        }
    }

    /// The documentation of each of `files` the snapshot holds, in order.
    pub fn docs(&self, files: &[FileId]) -> Vec<crate::DocModule> {
        let texts: Vec<(&str, &str)> = (files.iter())
            .filter_map(|f| self.0.files.get(f).map(|t| (f.path(), &**t)))
            .collect();
        cpl_driver::facade::doc_files(&texts)
    }

    /// Std's documentation, module by module, as `cpl doc` and the site's reference read it;
    /// `Err` says why std could not be read.
    pub fn std_docs(&self) -> Result<Vec<crate::DocModule>, String> {
        self.0.session.std_docs()
    }

    /// `file`'s answers, if the workspace holds it.
    pub fn file(&self, file: &FileId) -> Option<FileApi<'_>> {
        let (id, text) = self.0.files.get_key_value(file)?;
        Some(FileApi {
            snapshot: self,
            id,
            text,
        })
    }
}

/// The answers on one file of a snapshot.
pub struct FileApi<'a> {
    snapshot: &'a Snapshot,
    id: &'a FileId,
    text: &'a Arc<str>,
}

impl FileApi<'_> {
    pub fn text(&self) -> &Arc<str> {
        self.text
    }

    pub fn line_index(&self) -> LineIndex {
        let lines = &self.snapshot.0.lines;
        match lines.get(self.id) {
            Some(l) => l.get_or_init(|| LineIndex::new(self.text.clone())).clone(),
            None => LineIndex::new(self.text.clone()),
        }
    }

    /// The file laid out in `style`: the one formatter `cpl fmt` and the editor's formatting share.
    pub fn format(&self, style: &Style) -> Result<String, FormatError> {
        cpl_fmt::format_with(self.text, style)
    }

    /// The edits that format the file, smallest first-to-last line replacements; `None` on a
    /// file with syntax errors, which formatting would have to guess at (structure.md 3).
    pub fn format_edits(&self, style: &Style) -> Option<Vec<(Span, String)>> {
        if !self.diagnostics(Depth::Syntax).is_empty() {
            return None;
        }
        let new = self.format(style).ok()?;
        Some(crate::diff::line_edits(self.text, &new))
    }

    /// The file's items and their members, read from its syntax, so a file whose bodies do
    /// not check still shows them (editor/features/structure.md section 2).
    pub fn outline(&self) -> Vec<OutlineItem> {
        cpl_driver::facade::outline(self.text)
    }

    /// The file's indented blocks, multi-line brackets and comment runs, by line.
    pub fn folds(&self) -> Vec<Fold> {
        cpl_driver::facade::folds(self.text)
    }

    /// The file's diagnostics up to `depth`, sorted by `(span.start, code)`, spans absolute.
    pub fn diagnostics(&self, depth: Depth) -> Vec<Diagnostic> {
        let all = self.snapshot.0.session.checked(self.id.path());
        let mut out: Vec<Diagnostic> = (all.into_iter())
            .filter(|(stage, _)| depth == Depth::Full || *stage == Stage::Syntax)
            .map(|(_, d)| d)
            .collect();
        out.sort_by_key(|d| (d.span.start, d.code.0));
        out.dedup();
        out
    }
}

#[cfg(test)]
mod tests;
