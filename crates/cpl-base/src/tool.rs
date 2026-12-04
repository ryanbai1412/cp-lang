//! What a tool asks the pipeline for and what it gets back: one definition each, so the
//! tool-facing API names the same types whichever pipeline answers it.

use cpl_diag::Span;
use std::sync::Arc;

/// The stack every thread that analyses a file runs on, natively and in WebAssembly alike: the
/// syntax's nesting cap (`MAX_NEST`, recovery.md R6) keeps every stage's recursion within it, so
/// no host's own default stack can give a different answer.
pub const ANALYSIS_STACK: usize = 8 << 20;

/// How far a file is taken before its diagnostics are reported.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layer {
    /// Syntax, names, types and ownership: what one file says on its own.
    Typed,
    /// Everything `run` and `build` would reject: the typed layer, then the
    /// whole program each of the file's roles (solution, `@interactor`,
    /// `@alt`, `@gen`, `@check`) makes.
    Program,
    /// The program layer of a file taken as a program even when it only
    /// declares (a library module, which `Program` leaves to the programs
    /// that use it), and with what is not built yet named: what judges an
    /// automatic fix, which must not break a file for any use.
    Built,
}

/// A file's exact text.
pub type Text = Arc<str>;

/// Where a module the snapshot's files import comes from when the snapshot
/// does not hold it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum World {
    /// The folders `cp.toml` and `lib.toml` name, on disk. A file is read
    /// once, the first time a query needs it, and kept for the session.
    #[default]
    Disk,
    /// Nothing outside the snapshot: a host with no file system (the
    /// browser, a sandbox). `use kit.m` finds `kit/m.cp` among the files,
    /// through the `cp.toml` among them.
    Closed,
}

/// Where a name is declared: a span of the file at `path`, which may be
/// another file of the snapshot or a module of std.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Definition {
    pub path: String,
    pub span: Span,
}

/// What an editor shows for a place in a file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Hover {
    /// The name or expression asked about, in file positions.
    pub span: Span,
    pub text: String,
    /// The `///` comment above the declaration, wherever it is declared.
    pub doc: Option<String>,
    /// The cost the doc states, in the receiver's domains:
    /// `O(log |V|) amortized`.
    pub cost: Option<String>,
    /// What kind of value it is, when it has a type.
    pub typed: Option<Typed>,
    /// The text is a fn's signature, `fn name(..) -> ..`.
    pub signature: bool,
}

/// The kinds of value an editor treats apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Typed {
    Int,
    Fn,
    Other,
}

/// Which program of a file to build.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Root {
    /// The file's statements, top to bottom.
    Program,
    /// One `@test`, by name.
    Test(String),
    /// The `@interactor` fn, by name: the judge's side of a conversation.
    Interactor(String),
    /// The `@alt(program)` fn, by name, where the solution is called.
    Alt(String),
    /// The `@check` fn, by name.
    Checker(String),
    /// The `@gen` fn, by name, at a size.
    Generator(String, i64),
    /// The `@gen` fn, by name, reading its parameters from the input; the
    /// number is the line its call is reported at.
    GeneratorRead(String, u32),
    /// The file's `law`s, each sampled.
    Laws,
}

/// What to build from a file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Job {
    pub root: Root,
    /// Start every `@cached` field empty, as a first call finds it.
    pub cold_caches: bool,
}

impl Job {
    pub fn of(root: Root) -> Job {
        Job {
            root,
            cold_caches: false,
        }
    }

    /// The file with every `@cached` field starting empty.
    pub fn cold() -> Job {
        Job {
            root: Root::Program,
            cold_caches: true,
        }
    }

    /// The file as `cpl run` runs it.
    pub fn program() -> Job {
        Job::of(Root::Program)
    }
}

/// What an outline entry declares (editor/core.md section 8).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SymbolKind {
    Module,
    Function,
    Struct,
    Enum,
    Trait,
    TypeAlias,
    Constant,
    Impl,
    Field,
    Variant,
    Method,
}

/// One declaration of a file and the members nested in it; `range` covers the whole
/// declaration, `name_range` its name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OutlineItem {
    pub name: String,
    pub kind: SymbolKind,
    pub range: Span,
    pub name_range: Span,
    pub children: Vec<OutlineItem>,
}

/// What a fold hides.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FoldKind {
    /// An indented block or a bracket spanning lines.
    Region,
    /// A run of comment lines.
    Comment,
}

/// A foldable run of lines, zero-based and inclusive, `start_line < end_line`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fold {
    pub start_line: u32,
    pub end_line: u32,
    pub kind: FoldKind,
}
