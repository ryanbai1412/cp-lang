//! A built program and the verdict its diagnostics give: what every tool runs, prints as C++
//! and exits on.
use crate::runs::Sliced;
use crate::{Compiled, Diag, Form, Outcome, Stage};
use cpl_base::log::Log;
use cpl_cpp as cpp;
use std::collections::BTreeMap;
use std::sync::Arc;

/// What a program's diagnostics say about it, the one exit rule every tool reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    Accepted,
    /// A layer found an error in the program.
    Rejected,
    /// The pipeline does not build something the program uses; that says nothing about the
    /// program. A syntax error rejects it whatever a later layer refused.
    Refused,
}

/// A checked and built program: what it runs and what it prints as C++.
pub struct Program(pub(crate) Compiled);

/// The program's instances, the most of any one generic item, and its
/// optimized functions before the C++ size pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grown {
    pub insts: usize,
    pub widest: usize,
    pub fns: usize,
    /// Deep copies in ownership's output that the source wrote no `.clone()` for
    /// (`census::made`). Decision 767 allows none.
    pub made: usize,
}

/// C++ text, or the internal diagnostics of a submission pass the verifier refused.
pub(crate) type Printed<T> = Result<T, Arc<[Diag]>>;

/// The verifier refused a submission pass's output: the optimizer is at fault, not the
/// program, and no C++ is printed from what it made.
pub(crate) fn unverified(faults: Vec<String>) -> Arc<[Diag]> {
    (faults.into_iter())
        .map(|message| Diag {
            stage: Stage::Link,
            kind: crate::Kind::Verdict(cpl_diag::codes::INTERNAL),
            at: None,
            module: None,
            layer: Some("opt"),
            message,
            help: None,
            notes: Vec::new(),
            labels: Vec::new(),
            fixes: Vec::new(),
            src: None,
            origin: None,
        })
        .collect()
}

/// Named pieces of the C++ file, in order.
pub(crate) type Parts = Vec<(String, String)>;

impl Compiled {
    pub fn cpp(&self) -> Printed<String> {
        self.cpp_in(cpp::Style::Compact, Log::OFF, usize::MAX)
    }

    pub fn cpp_readable(&self) -> Printed<String> {
        self.cpp_in(cpp::Style::Readable, Log::OFF, usize::MAX)
    }

    pub fn cpp_parts(&self) -> Printed<Parts> {
        self.cpp_parts_in(
            cpp::Style::Compact,
            Log::OFF,
            usize::MAX,
            cpp::Output::default(),
        )
    }

    fn cpp_in(&self, style: cpp::Style, log: Log, budget: usize) -> Printed<String> {
        let parts = self.cpp_parts_in(style, log, budget, cpp::Output::default())?;
        Ok(parts.into_iter().map(|(_, text)| text).collect())
    }

    /// The instances after the submission passes, which only the C++ printer reads.
    pub(crate) fn submission(
        &self,
        stack: &cpl_ir::run::Stack,
        log: Log,
    ) -> Printed<Vec<cpl_ir::ir::Func<cpl_ir::prog::CTy>>> {
        cpl_opt::submission(&self.opt, &self.prog, stack, log).map_err(unverified)
    }

    // Keep the engine's cached IR independent of whole-program size decisions.
    // Both the optimizer and printer use the original run's stack charges.
    fn cpp_parts_in(
        &self,
        style: cpp::Style,
        log: Log,
        budget: usize,
        mut output: cpp::Output,
    ) -> Printed<Parts> {
        let stack = cpl_ir::run::Stack::new(&self.prog, self.limits);
        let mut funcs = self.submission(&stack, log)?;
        output.release = (self.checks == crate::Checks::NONE).then(|| cpp::Release {
            budget,
            write_only: cpl_opt::write_only(&mut funcs, &self.prog),
        });
        let shared =
            cpl_opt::shared_literals(&mut funcs, &self.prog, &stack, log).map_err(unverified)?;
        Ok(cpp::parts_with_stack(
            shared.as_ref().unwrap_or(&self.prog),
            &funcs,
            &self.lines,
            &self.limits,
            style,
            &stack,
            output,
        ))
    }
}

impl Verdict {
    /// What a build says of its program: accepted when it built, refused when every error is a
    /// form not built yet (and none is a syntax error), else rejected.
    pub fn of(built: &Result<std::sync::Arc<Program>, std::sync::Arc<[Diag]>>) -> Verdict {
        let Err(ds) = built else {
            return Verdict::Accepted;
        };
        let syntax = |d: &Diag| d.stage == Stage::Syntax && !d.is_refusal();
        match ds.iter().any(Diag::is_refusal) && !ds.iter().any(syntax) {
            true => Verdict::Refused,
            false => Verdict::Rejected,
        }
    }
}

impl Program {
    pub fn counted_cases(&self) -> bool {
        self.0.counted_cases
    }

    /// Only reachable bodies are linked. An unused foreign declaration needs no C++ compiler.
    pub fn requires_cpp(&self) -> bool {
        self.0.prog.insts.iter().any(|f| f.cpp.is_some())
    }

    /// Runs on the engine, on the calling thread.
    pub fn run(&self, input: &str) -> Outcome {
        self.0.run(input)
    }

    /// The engine, which starts runs of the program as sessions (contract 7).
    pub fn engine(&self) -> cpl_engine::Engine<'_> {
        self.0.engine()
    }

    /// Runs a checker with independent test and candidate streams (R06.4.3).
    pub fn judge(&self, test: Vec<u8>, candidate: Vec<u8>) -> Outcome {
        let mut input = self.input("");
        input.io = cpl_ir::run::Io::Judged(test, Box::new(std::io::Cursor::new(candidate)));
        self.run_on(input)
    }

    /// Runs `input` on the engine, on the calling thread.
    pub fn run_on(&self, input: cpl_ir::run::RunInput) -> Outcome {
        self.0.run_on(input)
    }

    /// A run that reads `from` as the program reads and writes `to` as it flushes (R10.4).
    pub fn streamed(
        &self,
        from: Box<dyn std::io::Read + Send>,
        to: Box<dyn std::io::Write + Send>,
    ) -> cpl_ir::run::RunInput {
        self.0.streamed(from, to)
    }

    /// The span of the user's file trap `t` names; none for a trap outside it.
    pub fn site(&self, t: &crate::Trap) -> Option<cpl_diag::Span> {
        self.0.site(self.0.placed(t))
    }

    /// A run on the engine stepped in slices, `go_on` asked between them (`Compiled::sliced`).
    pub fn sliced(
        &self,
        stdin: Vec<u8>,
        out: Box<dyn std::io::Write + Send>,
        slice: u64,
        record: bool,
        case_limit: usize,
        go_on: &mut dyn FnMut(u64) -> u64,
    ) -> Sliced {
        self.0.sliced(stdin, out, slice, record, case_limit, go_on)
    }

    /// What the reference interpreter runs in `form`: the tests' oracle, which nothing else runs.
    pub fn form(&self, form: Form) -> (&cpl_link::Program, &[cpl_ir::ir::Func<cpl_ir::prog::CTy>]) {
        self.0.form(form)
    }

    pub fn cpp(&self) -> Printed<String> {
        self.0.cpp()
    }

    /// The file a judge takes: `source`, the CP Lang this was built from, heading `cpp()`.
    pub fn judge_file(&self, source: &str, version: &str) -> Printed<String> {
        self.judge_file_logged(source, version, usize::MAX, Log::OFF)
    }

    /// Count the mandatory source header against the judge's byte limit.
    pub fn judge_file_logged(
        &self,
        source: &str,
        version: &str,
        limit: usize,
        log: Log,
    ) -> Printed<String> {
        let parts = self.fitted_parts(source, version, limit, log, cpp::Output::default())?;
        Ok(parts.into_iter().map(|(_, text)| text).collect())
    }

    /// Keep the fitted pieces together so reporting sizes never emits the program twice.
    pub fn judge_parts(
        &self,
        source: &str,
        version: &str,
        limit: usize,
        log: Log,
        pragmas: String,
        thread_stack: Option<u64>,
    ) -> Printed<Parts> {
        self.fitted_parts(
            source,
            version,
            limit,
            log,
            cpp::Output::judge(pragmas, thread_stack),
        )
    }

    fn fitted_parts(
        &self,
        source: &str,
        version: &str,
        limit: usize,
        log: Log,
        output: cpp::Output,
    ) -> Printed<Parts> {
        let header = cpp::headed(source, "", version);
        let budget = limit.saturating_sub(header.len());
        let mut parts = self
            .0
            .cpp_parts_in(cpp::Style::Compact, log, budget, output)?;
        parts.insert(0, ("source".into(), header));
        Ok(parts)
    }

    /// `cpp()` laid out to read.
    pub fn cpp_readable(&self) -> Printed<String> {
        self.0.cpp_readable()
    }

    /// `cpp()` cut into its named parts.
    pub fn cpp_parts(&self) -> Printed<Parts> {
        self.0.cpp_parts()
    }

    /// Trace the submission passes while emitting the same parts as the unlogged build.
    pub fn cpp_parts_logged(&self, style: cpp::Style, log: Log) -> Printed<Parts> {
        self.0
            .cpp_parts_in(style, log, usize::MAX, cpp::Output::default())
    }

    /// What the program grew into (check counter.instances).
    pub fn grown(&self) -> Grown {
        let insts = &self.0.prog.insts;
        let mut per: BTreeMap<_, usize> = BTreeMap::new();
        insts
            .iter()
            .for_each(|f| *per.entry(&f.key).or_default() += 1);
        Grown {
            insts: insts.len(),
            widest: per.values().max().copied().unwrap_or(0),
            fns: self.0.opt.len(),
            made: (insts.iter())
                .map(|f| cpl_ir::census::made(f, &self.0.prog).len())
                .sum(),
        }
    }

    /// [`Program::grown`] as `NAME<TAB>N` lines.
    pub fn counts(&self) -> String {
        let Grown {
            insts,
            widest,
            fns,
            made,
        } = self.grown();
        format!("insts\t{insts}\nwidest\t{widest}\nfns\t{fns}\nmade-copies\t{made}\n")
    }

    /// Everything that decides how the program runs, as text (`Compiled::emitted`).
    pub fn emitted(&self) -> Printed<String> {
        self.0.emitted()
    }

    /// What link reached beyond the program's lowering, one per line in the declarations'
    /// order, so two builds that reach alike print alike whatever order they asked in.
    pub fn reached(&self) -> String {
        (self.0.reach.iter()).map(|r| format!("{r:?}\n")).collect()
    }

    /// A run of all of `input` under the judge's limits, for any engine.
    pub fn input(&self, input: &str) -> cpl_ir::run::RunInput {
        self.0.input(input)
    }

    /// What trap `t` of a run writes to stderr, its lines found from the source.
    pub fn said(&self, t: &crate::Trap) -> String {
        self.0.said(t)
    }

    pub fn proved(&self) -> &[cpl_ir::ir::Proved] {
        self.0.proved()
    }

    /// The optimizer's transforms, and with `--opt-limit N` the last one run, as `fn:pass`.
    pub fn transforms(&self) -> (usize, Option<&str>) {
        (self.0.transforms, self.0.last_transform.as_deref())
    }

    /// The instances holding an error type, which the checker should have refused or resolved.
    pub fn error_typed(&self) -> Vec<String> {
        self.0.error_typed()
    }
}
