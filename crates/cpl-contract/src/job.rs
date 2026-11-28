//! What to build from a file: the root a program starts at, how its caches start, and how
//! far a file is taken before its diagnostics are reported.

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
