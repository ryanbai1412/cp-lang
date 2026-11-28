//! Contract 0: the snapshot, the only input of every query, and the build facts it carries.

use crate::{FileId, Text, World};
use std::sync::Arc;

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

/// Which checks a build keeps: a checked build keeps all, release none but those a
/// `with checks(..: on)` or the judge's `release_checks:` keeps (R09.4).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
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
}

/// Std's texts by module name, as the tool that made the snapshot read them.
pub type StdTexts = Arc<[(String, Text)]>;

/// The only input of every query: the files, where the libraries they use are found, std's
/// texts and what the build is for. The tool that makes it reads every text; no layer reads a
/// file. Cheap to clone; equal snapshots give equal answers.
#[derive(Clone)]
pub struct Snapshot(Arc<Held>);

#[derive(Clone)]
struct Held {
    /// In the order of their ids, each once.
    files: Vec<(FileId, Text)>,
    world: World,
    std: StdTexts,
    events: bool,
    bodies: bool,
    judge: Option<Judge>,
    checks: Checks,
}

impl Snapshot {
    /// No files and no std yet; the libraries the files use are found in `world`.
    pub fn new(world: World) -> Snapshot {
        Snapshot(Arc::new(Held {
            files: Vec::new(),
            world,
            std: Arc::new([]),
            events: false,
            bodies: false,
            judge: None,
            checks: Checks::CHECKED,
        }))
    }

    /// This snapshot with `file` holding `text`.
    pub fn with_file(&self, file: impl AsRef<str>, text: impl AsRef<str>) -> Snapshot {
        let (file, text) = (FileId::new(file.as_ref()), Text::from(text.as_ref()));
        self.changed(|h| match h.files.binary_search_by(|(f, _)| f.cmp(&file)) {
            Ok(at) => h.files[at].1 = text,
            Err(at) => h.files.insert(at, (file, text)),
        })
    }

    /// This snapshot without `file`.
    pub fn without_file(&self, file: &FileId) -> Snapshot {
        self.changed(|h| h.files.retain(|(f, _)| f != file))
    }

    /// This snapshot checked against the std whose module texts are `std`.
    pub fn with_std_texts(&self, std: impl Into<StdTexts>) -> Snapshot {
        let std = std.into();
        self.changed(|h| h.std = std)
    }

    pub fn text(&self, file: &FileId) -> Option<&Text> {
        let files = &self.0.files;
        (files.binary_search_by(|(f, _)| f.cmp(file)))
            .ok()
            .map(|at| &files[at].1)
    }

    pub fn files(&self) -> impl Iterator<Item = (&FileId, &Text)> {
        self.0.files.iter().map(|(f, t)| (f, t))
    }

    pub fn world(&self) -> World {
        self.0.world
    }

    pub fn std_texts(&self) -> &StdTexts {
        &self.0.std
    }

    /// Its runs report the semantic events, for trace.
    pub fn traced(&self) -> Snapshot {
        self.changed(|h| h.events = true)
    }

    pub fn events(&self) -> bool {
        self.0.events
    }

    /// Every `@fast` fn runs its CP body, not its op.
    pub fn with_bodies(&self) -> Snapshot {
        self.changed(|h| h.bodies = true)
    }

    pub fn bodies(&self) -> bool {
        self.0.bodies
    }

    /// Built for the judge `name`, whose memory limit is `memory_mb`. The tool resolves which
    /// judge that is (a `// judge:` line, a project config, a flag); the compiler only reads it.
    pub fn with_judge(&self, name: &str, memory_mb: u64) -> Snapshot {
        let judge = Judge {
            name: name.into(),
            memory_mb,
        };
        self.changed(|h| h.judge = Some(judge))
    }

    pub fn judge(&self) -> Option<&Judge> {
        self.0.judge.as_ref()
    }

    /// This snapshot built keeping `checks`: a checked build keeps all, release what
    /// `with checks(..: on)` and the judge's `release_checks:` keep.
    pub fn with_checks(&self, checks: Checks) -> Snapshot {
        self.changed(|h| h.checks = checks)
    }

    pub fn checks(&self) -> Checks {
        self.0.checks
    }

    fn changed(&self, change: impl FnOnce(&mut Held)) -> Snapshot {
        let mut held = Held::clone(&self.0);
        change(&mut held);
        Snapshot(Arc::new(held))
    }
}
