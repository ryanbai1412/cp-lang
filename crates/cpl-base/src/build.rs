//! Facts about the build a program is checked for, passed down by the pipeline as plain data.

/// The judge a program is built for, as far as checking reads it (R03.1.9).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Judge {
    pub name: String,
    pub memory_mb: u64,
}

/// One check's name in `with checks(..)`, `release_checks:` and diagnostics (R09.3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CheckName {
    Bounds,
    Ranges,
    Overflow,
    Unwrap,
    Div,
    Asserts,
    Reads,
}

impl CheckName {
    /// Each check by the name the source writes, the one list (R09.3).
    pub const ALL: [(&'static str, CheckName); 7] = [
        ("bounds", CheckName::Bounds),
        ("ranges", CheckName::Ranges),
        ("overflow", CheckName::Overflow),
        ("unwrap", CheckName::Unwrap),
        ("div", CheckName::Div),
        ("asserts", CheckName::Asserts),
        ("reads", CheckName::Reads),
    ];
    pub fn named(text: &str) -> Option<CheckName> {
        (CheckName::ALL.iter()).find_map(|&(n, c)| (n == text).then_some(c))
    }
}

/// Which checks a build keeps (contract 0): a checked build keeps all, release none but those
/// a `with checks(..: on)` or the judge's `release_checks:` keeps (R09.4).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub struct Checks(u8);

impl Checks {
    pub const CHECKED: Checks = Checks(0x7f);
    /// No check: release before `with checks(..: on)`, and `unchecked:` in every build.
    pub const NONE: Checks = Checks(0);
    pub fn keeps(self, c: CheckName) -> bool {
        self.0 & (1 << c as u8) != 0
    }
    pub fn with(self, c: CheckName, on: bool) -> Checks {
        match on {
            true => Checks(self.0 | 1 << c as u8),
            false => Checks(self.0 & !(1 << c as u8)),
        }
    }
    /// The checks either keeps.
    pub fn join(self, o: Checks) -> Checks {
        Checks(self.0 | o.0)
    }
    /// These checks with the ones `names` holds taken from `from` instead.
    pub fn taking(self, from: Checks, names: Checks) -> Checks {
        Checks(self.0 & !names.0 | from.0 & names.0)
    }
}

/// What a build is for, as checking reads it: its judge and the checks it keeps (contract 0).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Build {
    pub judge: Option<Judge>,
    pub checks: Checks,
    pub entry: Entry,
}

impl Build {
    /// What checking reads of this build: everything but the judge, which only what is said
    /// of the answers (E0904) and the run's limits read (core-plan.md W3).
    pub fn checking(&self) -> Build {
        Build {
            judge: None,
            ..self.clone()
        }
    }
    /// A build of the file's top level.
    pub fn program(judge: Option<Judge>, checks: Checks) -> Build {
        Build {
            judge,
            checks,
            entry: Entry::Program,
        }
    }
}

/// Where a build's run starts: the subset of contract 9's `Job` cpl-driver builds today, each
/// variant the `tool::Root` of its name. A commit that builds another root adds its
/// variant, and the one that builds the last replaces this with `Job`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Entry {
    /// The file's top level.
    Program,
    /// The `@test` fn of this name, after the file's top-level declarations (R06.4.17).
    Test(String),
    /// The `@interactor` fn of this name, after the file's `const` and `impl` lines, handed the
    /// solution it talks to (R06.4.3).
    Interactor(String),
}
