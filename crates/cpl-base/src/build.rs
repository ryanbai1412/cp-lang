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

/// The checks a `with checks(..)` turns on or off over the build's (R09.4): what a body keeps,
/// relative to whichever build it is linked into, so its answer is the same in each (W3).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash, Default)]
pub struct Keeps {
    set: u8,
    on: u8,
}

impl Keeps {
    /// No check, in every build (`unchecked:`).
    pub const NONE: Keeps = Keeps { set: 0x7f, on: 0 };
    pub fn with(self, c: CheckName, on: bool) -> Keeps {
        let bit = 1 << c as u8;
        Keeps {
            set: self.set | bit,
            on: if on { self.on | bit } else { self.on & !bit },
        }
    }
    /// The checks kept in a build that keeps `base`.
    pub fn over(self, base: Checks) -> Checks {
        Checks(base.0 & !self.set | self.on & self.set)
    }
    /// Only what these keep of the checks `names` holds; the rest as the build keeps them.
    pub fn only(self, names: Checks) -> Keeps {
        Keeps {
            set: self.set & names.0,
            on: self.on & names.0,
        }
    }
    /// Only what these change of the checks `base` keeps.
    pub fn against(self, base: Checks) -> Keeps {
        let set = self.set & (self.on ^ base.0);
        Keeps {
            set,
            on: self.on & set,
        }
    }
    /// Whether check `c` is kept here whatever the build: none where the build decides.
    pub fn decides(self, c: CheckName) -> Option<bool> {
        let bit = 1 << c as u8;
        (self.set & bit != 0).then_some(self.on & bit != 0)
    }
    /// Whether these keep every check as the build does.
    pub fn as_built(self) -> bool {
        self.set == 0
    }
}

/// What a build is for, as checking reads it: its judge and the checks it keeps (contract 0).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Build {
    pub judge: Option<Judge>,
    pub checks: Checks,
    pub entry: Entry,
    pub roots: RootSet,
}

impl Build {
    /// What checking reads of this build: everything but the judge, which only what is said
    /// of the answers (E0904) and the run's limits read (core-plan.md W3).
    pub fn checking(&self) -> Build {
        Build {
            judge: None,
            roots: RootSet::Main,
            ..self.clone()
        }
    }
    /// What typing reads of this build: neither its judge nor the checks it keeps, which a body
    /// keeps relative to the build (`Keeps`) and lowering resolves (core-plan.md W3).
    pub fn typing(&self) -> Build {
        Build {
            judge: None,
            checks: Checks::CHECKED,
            roots: RootSet::Main,
            ..self.clone()
        }
    }
    /// A build of the file's top level.
    pub fn program(judge: Option<Judge>, checks: Checks) -> Build {
        Build {
            judge,
            checks,
            entry: Entry::Program,
            roots: RootSet::Main,
        }
    }
}

/// The fns a build's runs may start in, so link instances them whether or not main calls them:
/// a run, the judge's or C++'s only main; a session's (contract 7) main and every fn with one
/// instance, any of which `Session::call` may name. Only link reads it: checking and typing
/// answers are the same for both.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum RootSet {
    #[default]
    Main,
    Callable,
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
    /// The checker, reading the test and a separate stream of candidate output.
    Checker(String),
    /// Whole-program stress roots, each in its own fresh run.
    Generator(String),
    Alt(String),
    /// The whole program with each call of `of` calling its `@alt(of)` fn `alt` instead
    /// (Rstress.1).
    Swapped {
        alt: String,
        of: String,
    },
    /// The whole program with its caches cold: a method's writes to `@cache` fields never
    /// reach its receiver (R09.3.8).
    Cold,
    /// The whole program sampling laws: each value a constructor makes of a type with laws is
    /// checked against them (R08.3.3).
    Laws,
}
