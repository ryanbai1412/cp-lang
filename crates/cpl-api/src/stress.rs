//! Whole-program differential testing (R06.4.3). Compile once per root,
//! start fresh sessions for each input, and stop at the first disagreement.
use crate::dev::{file_roots, Build, Entry, Program, Root};
use crate::{Answer, Diagnostic, FileId, Snapshot, Span};
use cpl_driver::host;
use std::sync::Arc;

pub enum StressResult {
    /// Every saved case and every new round agreed; `saved` counts the saved cases.
    Agree {
        saved: usize,
    },
    /// The first failure: a saved case's path when one still fails, else a new input,
    /// shrunk when it came from the program's own reads.
    Failed {
        input: String,
        reason: String,
        saved: Option<String>,
    },
    Unsupported(String),
}

struct Programs {
    solution: Arc<Program>,
    generator: Option<Arc<Program>>,
    alternatives: Vec<(String, Arc<Program>)>,
    checkers: Vec<Arc<Program>>,
}

impl Programs {
    fn difference(&self, input: &str) -> Option<String> {
        let run = self.solution.run(input);
        if let Some(t) = run.trap {
            return Some(format!("solution trapped: {}", t.msg));
        }
        for (name, alt) in &self.alternatives {
            let other = alt.run(input);
            if let Some(t) = other.trap {
                return Some(format!("{name} trapped: {}", t.msg));
            }
            if run.output != other.output {
                let common = run
                    .output
                    .split_inclusive('\n')
                    .zip(other.output.split_inclusive('\n'))
                    .take_while(|(a, b)| a == b)
                    .count();
                return Some(format!(
                    "first difference at line {}\nsolution:\n{}\n{name}:\n{}",
                    common + 1,
                    run.output,
                    other.output
                ));
            }
        }
        for checker in &self.checkers {
            if let Some(t) = checker
                .judge(input.as_bytes().to_vec(), run.output.as_bytes().to_vec())
                .trap
            {
                return Some(format!("checker rejected solution: {}", t.msg));
            }
        }
        None
    }

    fn generate(&self, generator: &Program, seed: u64) -> Result<String, String> {
        let run = generator.engine().run_seeded(generator.input(""), seed);
        match run.trap {
            Some(t) => Err(t.msg),
            None => Ok(run.output),
        }
    }

    /// Move each read toward its lower bound while the failure remains. Every
    /// accepted step lowers the total distance, so the search terminates.
    fn shrink(
        &self,
        mut values: Vec<i128>,
        ranges: &[(i64, i64)],
        mut reason: String,
    ) -> (String, String) {
        'smaller: loop {
            for i in 0..values.len() {
                let (lo, cur) = (i128::from(ranges[i].0), values[i]);
                for next in [lo, lo + (cur - lo) / 2, cur - 1] {
                    if next >= cur || next < lo {
                        continue;
                    }
                    let mut tried = values.clone();
                    tried[i] = next;
                    if let Some(r) = self.difference(&lines(&tried)) {
                        (values, reason) = (tried, r);
                        continue 'smaller;
                    }
                }
            }
            return (lines(&values), reason);
        }
    }
}

/// One uniform draw per read, each within its declared range.
fn draws(seed: u64, ranges: &[(i64, i64)]) -> Vec<i128> {
    let mut state = seed;
    ranges
        .iter()
        .map(|&(lo, hi)| {
            let width = i128::from(hi) - i128::from(lo) + 1;
            i128::from(lo) + i128::from(host::draw(&mut state)) % width
        })
        .collect()
}

fn lines(values: &[i128]) -> String {
    values.iter().map(|x| format!("{x}\n")).collect()
}

pub(super) fn compare(
    snapshot: &Snapshot,
    id: &FileId,
    text: &str,
    mut seed: u64,
    cases: u64,
    saved: &[(String, String)],
    laws: bool,
) -> Answer<Result<StressResult, Vec<Diagnostic>>> {
    let mut entries = vec![Entry::Program];
    if laws {
        entries.push(Entry::Laws);
    }
    for root in file_roots(text) {
        entries.push(match root {
            Root::Alt(name) => Entry::Alt(name),
            Root::Generator(name, _) => Entry::Generator(name),
            Root::Checker(name) => Entry::Checker(name),
            _ => continue,
        });
    }
    for (alt, of) in host::inner_alts(text) {
        entries.push(Entry::Swapped { alt, of });
    }
    if host::has_cache(text) {
        entries.push(Entry::Cold);
    }
    let mut solution = None;
    let mut generator = None;
    let mut alternatives = Vec::new();
    let mut checkers = Vec::new();
    let mut sampled = None;
    for entry in entries {
        let program = match snapshot.build(id, &Build::of(entry.clone()))? {
            Ok(program) => program,
            Err(ds) => {
                return Ok(Err(
                    snapshot.sorted(ds.iter().map(|d| d.diagnostic()).collect())
                ))
            }
        };
        match entry {
            Entry::Program => solution = Some(program),
            Entry::Generator(_) => {
                if generator.replace(program).is_some() {
                    return Ok(Err(vec![Diagnostic::error(
                        crate::codes::BAD_TOOL_FN,
                        Span::new(0, 0),
                        "expected at most one input generator",
                    )]));
                }
            }
            Entry::Alt(name) | Entry::Swapped { alt: name, .. } => {
                alternatives.push((name, program));
            }
            Entry::Cold => alternatives.push(("caches cold".into(), program)),
            Entry::Laws => sampled = Some(program),
            Entry::Checker(_) => checkers.push(program),
            _ => unreachable!(),
        }
    }
    if alternatives.is_empty() && checkers.is_empty() {
        return Ok(Ok(StressResult::Unsupported(
            "stress needs an @alt or @check".into(),
        )));
    }
    // Laws first: a broken law explains a disagreement it causes (R08.3.3).
    if let Some(laws) = sampled {
        alternatives.insert(0, ("laws".into(), laws));
    }
    let ranges = if generator.is_none() {
        let key = snapshot.key(id, &Build::default());
        match snapshot.ask(|db| host::stress_ranges(db, &key))? {
            Ok(Some(ranges)) => ranges,
            Ok(None) => {
                return Ok(Ok(StressResult::Unsupported(
                    "use @gen for this input shape".into(),
                )))
            }
            Err(e) => return Ok(Err(vec![host::internal(&e)])),
        }
    } else {
        Vec::new()
    };
    let programs = Programs {
        solution: solution.unwrap(),
        generator,
        alternatives,
        checkers,
    };
    for (path, input) in saved {
        if let Some(reason) = programs.difference(input) {
            return Ok(Ok(StressResult::Failed {
                input: input.clone(),
                reason,
                saved: Some(path.clone()),
            }));
        }
    }
    if ranges.iter().any(|&(lo, hi)| lo > hi) {
        return Ok(Ok(StressResult::Unsupported(
            "an input range is empty".into(),
        )));
    }
    for _ in 0..cases {
        let case = host::draw(&mut seed);
        let failed = match &programs.generator {
            Some(generator) => match programs.generate(generator, case) {
                Err(reason) => Some((String::new(), format!("generator trapped: {reason}"))),
                Ok(input) => programs.difference(&input).map(|reason| (input, reason)),
            },
            None => {
                let values = draws(case, &ranges);
                programs
                    .difference(&lines(&values))
                    .map(|reason| programs.shrink(values, &ranges, reason))
            }
        };
        if let Some((input, reason)) = failed {
            return Ok(Ok(StressResult::Failed {
                input,
                reason,
                saved: None,
            }));
        }
    }
    Ok(Ok(StressResult::Agree { saved: saved.len() }))
}

/// Syntactic roles survive incomplete edits. Only the selected entry is built,
/// so comparing a saved input does not require a working generator.
#[derive(Default)]
pub struct StressRoles {
    pub alternatives: Vec<(String, String)>,
    pub generators: Vec<String>,
}

pub enum StressStep {
    Brute(String),
    Generate { seed: u64, index: u64 },
}

impl StressRoles {
    pub fn discover(text: &str) -> Self {
        let mut roles = Self::default();
        for root in file_roots(text) {
            match root {
                Root::Alt(name) => roles.alternatives.push((name, "program".into())),
                Root::Generator(name, _) => roles.generators.push(name),
                _ => {}
            }
        }
        roles.alternatives.extend(host::inner_alts(text));
        roles
    }

    /// None means this shape needs an explicit generator.
    pub fn ranges(&self, snapshot: &Snapshot, root: &FileId) -> Answer<Option<Vec<(i64, i64)>>> {
        if !self.generators.is_empty() {
            return Ok(None);
        }
        let key = snapshot.key(root, &Build::default());
        Ok(snapshot
            .ask(|db| host::stress_ranges(db, &key))?
            .ok()
            .flatten()
            .filter(|rs| !rs.is_empty() && rs.iter().all(|(lo, hi)| lo <= hi)))
    }

    /// A generated input is either drawn directly from typed reads or produced
    /// by a cancellable generator run. Keep all seed arithmetic in Rust.
    pub fn prepare(
        &self,
        snapshot: &Snapshot,
        root: &FileId,
        step: StressStep,
        mut input: crate::RunInput,
    ) -> Answer<Result<StressAction, Vec<Diagnostic>>> {
        let error = |message: &str| {
            Err(vec![Diagnostic::error(
                crate::codes::BAD_TOOL_FN,
                Span::new(0, 0),
                message,
            )])
        };
        let (entry, seed) = match step {
            StressStep::Brute(alt) => {
                let Some((_, of)) = self.alternatives.iter().find(|(name, _)| name == &alt) else {
                    return Ok(error("select an available @alt function"));
                };
                let entry = if of == "program" {
                    Entry::Alt(alt)
                } else {
                    Entry::Swapped {
                        alt,
                        of: of.clone(),
                    }
                };
                (entry, None)
            }
            StressStep::Generate { seed, index } => {
                let case = host::case_seed(seed, index);
                match self.generators.as_slice() {
                    [] => {
                        let Some(ranges) = self.ranges(snapshot, root)? else {
                            return Ok(error("use @gen for this input shape"));
                        };
                        let text = lines(&draws(case, &ranges));
                        if text.len() > input.limits.output {
                            return Ok(error("generated input exceeds the output limit"));
                        }
                        return Ok(Ok(StressAction::Input(text)));
                    }
                    [name] => {
                        input.stdin.clear();
                        (Entry::Generator(name.clone()), Some(case))
                    }
                    _ => return Ok(error("expected at most one input generator")),
                }
            }
        };
        Ok(snapshot
            .build_entry(root, Build::of(entry))?
            .map(|program| StressAction::Run(crate::PreparedRun::stress(program, input, seed))))
    }
}

pub enum StressAction {
    Input(String),
    Run(crate::PreparedRun),
}
