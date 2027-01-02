//! The C++ a contestant submits (contract 9's `emit_cpp`): the program built for a judge with
//! checks off by default (decision 299), held to the source size the judge takes (decision 762).
use crate::{Answer, Diagnostic, FileId, Snapshot};
use cpl_base::build::{CheckName, Checks, Judge};
use cpl_driver::host;
pub use cpl_judge::Profile as JudgeProfile;

/// The three judge levels in decisions 299 and 450.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum JudgeChecks {
    #[default]
    None,
    Traps,
    All,
}

impl JudgeChecks {
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Traps => "traps",
            Self::All => "all",
        }
    }

    fn checks(self) -> Checks {
        match self {
            Self::None => Checks::NONE,
            Self::Traps => Checks::NONE
                .with(CheckName::Bounds, true)
                .with(CheckName::Div, true)
                .with(CheckName::Asserts, true),
            Self::All => Checks::CHECKED,
        }
    }
}

/// A judge build's C++ and the source limit it is held to.
pub struct CppFile {
    pub text: String,
    /// Named sections in file order and their emitted byte lengths.
    pub sizes: Vec<(String, usize)>,
    /// The most bytes of source the judge takes.
    pub limit: usize,
    /// The size worth a warning.
    pub warn_at: usize,
}

/// Where a `CppFile` stands against its judge's source limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Fits,
    /// Over the warning size: it fits, but a bigger program may not.
    Warn,
    /// Over the limit: the judge refuses it, so the build fails.
    Over,
}

impl Fit {
    pub fn name(self) -> &'static str {
        match self {
            Fit::Fits => "fits",
            Fit::Warn => "warn",
            Fit::Over => "over",
        }
    }
}

impl CppFile {
    pub fn fit(&self) -> Fit {
        match self.text.len() {
            n if n > self.limit => Fit::Over,
            n if n > self.warn_at => Fit::Warn,
            _ => Fit::Fits,
        }
    }
}

/// The judge a file is for when no project or command line chooses: the one its
/// `// judge:` line names, else `generic`; `Err` names a judge cpl does not know.
pub fn judge_of(source: &str) -> Result<JudgeProfile, String> {
    let name = cpl_judge::named_in(source).unwrap_or("generic");
    cpl_judge::builtin(name).ok_or_else(|| format!("no judge is called `{name}`"))
}

impl Snapshot {
    /// `root` built for `profile` with every check off, as C++, or the diagnostics that stop
    /// the build.
    pub fn emit_cpp(
        &self,
        root: &FileId,
        profile: &JudgeProfile,
    ) -> Answer<Result<CppFile, Vec<Diagnostic>>> {
        self.emit_cpp_with_checks(root, profile, JudgeChecks::None)
    }

    /// Emit the same fitted submission with the selected runtime checks.
    pub fn emit_cpp_with_checks(
        &self,
        root: &FileId,
        profile: &JudgeProfile,
        level: JudgeChecks,
    ) -> Answer<Result<CppFile, Vec<Diagnostic>>> {
        let judge = Judge {
            name: profile.name.clone(),
            memory_mb: profile.memory_mb,
        };
        let build = crate::dev::Build {
            judge: Some(judge),
            ..Default::default()
        };
        let key = host::BuildKey {
            checks: level.checks(),
            ..self.key(root, &build)
        };
        let source = self.source(root)?.unwrap_or_default();
        let file = self.ask(|db| {
            host::program(db, &key).and_then(|program| {
                program.judge_parts(
                    &source,
                    cpl_build_id::VERSION,
                    profile.aim(),
                    db.log(),
                    target_pragmas(profile),
                    profile.thread_stack,
                )
            })
        })?;
        Ok(match file {
            Ok(parts) => Ok(CppFile {
                sizes: parts
                    .iter()
                    .map(|(key, text)| (key.clone(), text.len()))
                    .collect(),
                text: parts.into_iter().map(|(_, text)| text).collect(),
                limit: profile.limit(),
                warn_at: profile.warn_at(),
            }),
            Err(diags) => Err(self.sorted(diags.iter().map(|d| d.diagnostic()).collect())),
        })
    }
}

/// Judge.9. Only use the CPU features a known profile promises.
fn target_pragmas(profile: &JudgeProfile) -> String {
    let Some((isa, cpu)) = cpl_judge::ISAS.iter().find(|(_, cpu)| profile.cpu == *cpu) else {
        return String::new();
    };
    if cpu.is_empty() {
        return String::new();
    }
    let mut lines = format!("#pragma GCC target(\"{}\")\n", cpu.join(","));
    if *isa == "avx2" {
        lines.push_str("#pragma GCC optimize(\"O3,unroll-loops,fp-contract=off\")\n");
    }
    lines
}
