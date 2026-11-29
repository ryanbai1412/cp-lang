//! The data contracts 0 and 9 pass between a tool, the facade and the pipeline: one
//! definition each, so the facade's API names the same types whichever pipeline answers it.

pub use cpl_diag::FileId;
use cpl_diag::Span;
pub use cpl_prim::Prim;
use std::sync::Arc;

/// How far a file is taken before its diagnostics are reported.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layer {
    /// Syntax, names and types: what one file says on its own.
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
