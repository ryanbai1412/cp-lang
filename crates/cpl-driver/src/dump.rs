//! Each fn's IR after a stage, under a label that names the same fn at every stage
//! (`cpl-dev dump`, signals.md 4.3): `name`, then `<type args>` for an instance, then `#ctx2`
//! or `#lent1` for a numbered copy.
use crate::host::{BuildKey, Program};
use crate::{Diag, Front, IrStage, Outcome};
use cpl_base::build::Build;
use cpl_base::log::Log;
use cpl_db::db::Db;
use cpl_ir::census::{self, Census};
use cpl_ir::ir::{Func, FuncKey};
use cpl_ir::run::RunLog;
use cpl_ir::show::{self, Names as _};
use cpl_items::decls::Decls;
use cpl_link::CTy;
use cpl_ty::ty::{FnId, StructId, Ty};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Each optimizer pass by name, in pass order, with every fn after it.
pub type Passes = Vec<(&'static str, Vec<Dumped>)>;

/// One fn after one stage.
pub struct Dumped {
    pub item: String,
    pub text: String,
}

/// What the dev answers read: the program a build key builds and the front half its names come
/// from, which a program its later layers reject still has.
pub struct Built {
    program: Result<Arc<Program>, Arc<[Diag]>>,
    front: Option<Front>,
}

impl Built {
    pub fn of(db: &Db, key: &BuildKey) -> Built {
        let build = Build::program(key.judge.clone(), key.checks);
        Built {
            program: crate::host::program(db, key),
            // The program's own answer says a front-half error, and the front is then none.
            front: crate::answered::answered(
                db,
                crate::front(db, &key.root, &build, None).map(Some),
            ),
        }
    }

    /// Nothing built, for `diags`: a file the workspace lacks, or a db error.
    pub fn failed(diags: Arc<[Diag]>) -> Built {
        Built {
            program: Err(diags),
            front: None,
        }
    }

    pub fn program(&self) -> &Result<Arc<Program>, Arc<[Diag]>> {
        &self.program
    }

    /// The IR at `stage` as one text (`cpl-dev dump-ir`): [`Built::dump`]'s fns in label order.
    pub fn ir(&self, stage: IrStage) -> Result<String, Arc<[Diag]>> {
        Ok(self
            .dump(stage)?
            .into_iter()
            .map(|d| d.text + "\n")
            .collect())
    }
}

impl Built {
    /// The program's fns after `stage`, by label; lowering's are the generic fns the program
    /// instantiates.
    pub fn dump(&self, stage: IrStage) -> Result<Vec<Dumped>, Arc<[Diag]>> {
        let built = self.program.clone();
        let Some(front) = self.front.as_ref() else {
            return Err(built.err().unwrap_or_else(|| Arc::from(Vec::new())));
        };
        // Raw IR comes before ownership, so a program ownership rejects still shows every fn.
        if let (IrStage::Raw, Err(_)) = (stage, &built) {
            let names = Named {
                d: &front.found.d,
                insts: Vec::new(),
            };
            let ty = |t: &Ty| show::ty(t, &names);
            let mut out: Vec<_> = (front.found.top.funcs.iter().chain(&front.found.written))
                .map(|f| (label(&f.name, &f.key, ""), show::func(f, &names, &ty)))
                .collect();
            out.sort();
            return Ok(unique(out));
        }
        let p = built?;
        let prog = &p.0.prog;
        let names = Named {
            d: &front.found.d,
            insts: inst_labels(prog, &front.found.d),
        };
        let linked = |fs: &[Func<CTy>]| {
            let ty = |t: &CTy| show::cty(t, &names);
            (fs.iter().enumerate())
                .map(|(i, f)| (names.inst(i), show::func(f, &names, &ty)))
                .collect::<Vec<_>>()
        };
        let mut out = match stage {
            IrStage::Raw => {
                let reached: std::collections::BTreeSet<_> =
                    prog.insts.iter().map(|f| &f.key).collect();
                let ty = |t: &Ty| show::ty(t, &names);
                (front.found.top.funcs.iter().chain(&front.found.written))
                    .filter(|f| reached.contains(&f.key))
                    .map(|f| (label(&f.name, &f.key, ""), show::func(f, &names, &ty)))
                    .collect()
            }
            IrStage::Owned => linked(&prog.insts),
            IrStage::Canonical => linked(&p.0.canon),
            IrStage::Optimized => linked(&p.0.opt),
        };
        out.sort();
        Ok(unique(out))
    }
}

impl Built {
    /// The program's instances after each optimizer pass, by pass name in pass order, each labelled
    /// as [`Built::dump`] labels it (`dump --after-all`).
    pub fn dump_passes(&self) -> Result<Passes, Arc<[Diag]>> {
        let p = self.program.clone()?;
        let Some(front) = self.front.as_ref() else {
            return Err(Arc::from(Vec::new()));
        };
        let prog = &p.0.prog;
        let names = Named {
            d: &front.found.d,
            insts: inst_labels(prog, &front.found.d),
        };
        let ty = |t: &CTy| show::cty(t, &names);
        let mut out: Vec<(&'static str, Vec<(String, String)>)> = Vec::new();
        for (i, after) in cpl_opt::optimize_passes(&p.0.canon, prog)
            .iter()
            .enumerate()
        {
            for (k, (pass, f)) in after.iter().enumerate() {
                if out.len() <= k {
                    out.push((pass, Vec::new()));
                }
                out[k].1.push((names.inst(i), show::func(f, &names, &ty)));
            }
        }
        let sorted = |mut fs: Vec<(String, String)>| {
            fs.sort();
            unique(fs)
        };
        Ok(out.into_iter().map(|(n, fs)| (n, sorted(fs))).collect())
    }

    /// Each instance of the program labelled as [`Built::dump`] labels it, by index: what
    /// a run reports its calls by (`RunLog::labels`). Empty when it doesn't build.
    pub fn labels(&self) -> Arc<[String]> {
        let (Ok(p), Some(front)) = (self.program.clone(), self.front.as_ref()) else {
            return Arc::from([]);
        };
        Arc::from(inst_labels(&p.0.prog, &front.found.d))
    }
}

impl Built {
    /// Each instance of the optimized program, or with `owned` of ownership's output before
    /// `opt`, labelled as [`Built::dump`] labels it, with what its code costs at run time
    /// (`cpl-dev code`), by label.
    pub fn census(&self, owned: bool) -> Result<Vec<(String, Census)>, Arc<[Diag]>> {
        let p = self.program.clone()?;
        let Some(front) = self.front.as_ref() else {
            return Err(Arc::from(Vec::new()));
        };
        let labels = inst_labels(&p.0.prog, &front.found.d);
        let clones = clone_instances(&p, front);
        let fs = if owned { &p.0.prog.insts } else { &p.0.opt };
        let mut out: Vec<(String, Census)> = (fs.iter().zip(labels))
            .map(|(f, l)| (l, census::of(f, &p.0.prog, &clones)))
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }

    /// Every deep copy the compiler made where the source wrote none, in each instance of the
    /// optimized program or with `owned` of ownership's output (`cpl-dev code --made`).
    pub fn made(&self, owned: bool) -> Result<Vec<(String, census::Made)>, Arc<[Diag]>> {
        let p = self.program.clone()?;
        let Some(front) = self.front.as_ref() else {
            return Err(Arc::from(Vec::new()));
        };
        let labels = inst_labels(&p.0.prog, &front.found.d);
        let fs = if owned { &p.0.prog.insts } else { &p.0.opt };
        Ok((fs.iter().zip(labels))
            .flat_map(|(f, l)| {
                census::made(f, &p.0.prog)
                    .into_iter()
                    .map(move |m| (l.clone(), m))
            })
            .collect())
    }

    /// Static deep-copy sites in reachable contestant code after the judge
    /// optimizer. Count a clone at its call site, excluding library internals.
    pub fn submission_copies(&self) -> Result<u64, Arc<[Diag]>> {
        let p = self.program.clone()?;
        let Some(front) = self.front.as_ref() else {
            return Err(Arc::from(Vec::new()));
        };
        let clones = clone_instances(&p, front);
        let prog = &p.0.prog;
        let stack = cpl_ir::run::Stack::new(prog, p.0.limits);
        let fs = cpl_opt::submission(&p.0.opt, prog, &stack, Log::OFF);
        let order = cpl_ir::run::CallOrder::new(prog, &fs);
        Ok(order
            .postorder
            .into_iter()
            .filter(|&i| i == prog.main || fs[i].written)
            .map(|i| &fs[i])
            .map(|f| u64::from(census::of(f, prog, &clones).copies))
            .sum())
    }
}

fn clone_instances(p: &Program, front: &Front) -> std::collections::BTreeSet<usize> {
    let clone = front.found.d.roles.clone;
    (p.0.prog.index.iter())
        .filter(|(k, _)| {
            let owner = k.func.decl().and_then(|f| front.found.d.f(f).owner);
            matches!(owner, Some(cpl_items::decls::Owner::Impl(i))
                    if Some(cpl_items::views::Items::imp(&*front.found.d, i).trait_.tr) == clone)
        })
        .map(|(_, &i)| i)
        .collect()
}

/// Each instance's label, by its index: what a linked call names.
pub(crate) fn inst_labels(prog: &cpl_link::Program, d: &Decls) -> Vec<String> {
    let names = Named {
        d,
        insts: Vec::new(),
    };
    let mut targs = vec![None::<String>; prog.insts.len()];
    for (k, &i) in &prog.index {
        let ts: Vec<String> = k.targs.iter().map(|t| show::cty(t, &names)).collect();
        let t = if ts.is_empty() {
            String::new()
        } else {
            format!("<{}>", ts.join(", "))
        };
        // Two keys for one instance: the smaller text, whatever order the map gives them in.
        if targs[i].as_ref().is_none_or(|old| t < *old) {
            targs[i] = Some(t);
        }
    }
    let labels = (prog.insts.iter().zip(targs))
        .map(|(f, t)| label(&f.name, &f.key, &t.unwrap_or_default()))
        .collect();
    unique_labels(labels)
}

fn label(name: &str, key: &FuncKey, targs: &str) -> String {
    match key {
        FuncKey::Ctx(_, k) => format!("{name}{targs}#ctx{k}"),
        FuncKey::Lent(_, k) => format!("{name}{targs}#lent{k}"),
        FuncKey::Main
        | FuncKey::Case
        | FuncKey::Decl(_)
        | FuncKey::Lambda(_)
        | FuncKey::Const(_) => format!("{name}{targs}"),
    }
}

/// `labels` with a repeated one numbered by its place among its namesakes: `f#2`.
fn unique_labels(labels: Vec<String>) -> Vec<String> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let total = labels
        .iter()
        .fold(BTreeMap::<&str, usize>::new(), |mut m, l| {
            *m.entry(l).or_default() += 1;
            m
        });
    let renamed: Vec<String> = (labels.iter())
        .map(|l| {
            let n = seen.entry(l.clone()).or_default();
            *n += 1;
            if total[l.as_str()] > 1 {
                format!("{l}#{n}")
            } else {
                l.clone()
            }
        })
        .collect();
    renamed
}

fn unique(fs: Vec<(String, String)>) -> Vec<Dumped> {
    let (items, texts): (Vec<String>, Vec<String>) = fs.into_iter().unzip();
    (unique_labels(items).into_iter().zip(texts))
        .map(|(item, text)| Dumped { item, text })
        .collect()
}

/// Fns and structs by their declared names, linked calls by instance label.
pub(crate) struct Named<'a> {
    pub(crate) d: &'a Decls,
    pub(crate) insts: Vec<String>,
}

impl show::Names for Named<'_> {
    fn func(&self, f: FnId) -> String {
        self.d.f(f).name.clone()
    }
    fn strukt(&self, s: StructId) -> String {
        self.d.s(s).name.clone()
    }
    fn sym(&self, s: cpl_base::sym::Sym) -> String {
        self.d.text(s).to_string()
    }
    fn inst(&self, i: usize) -> String {
        (self.insts.get(i).cloned()).unwrap_or_else(|| format!("inst{i}"))
    }
}

impl crate::Compiled {
    /// A run that trapped is a `run.trap` event under `run=debug@FN`, FN the fn it trapped in:
    /// its code, line and message, and the calls it left, innermost first, each by the label
    /// `dump` gives it and the line running in it (signals.md, automatic tracing).
    pub(crate) fn trapped(&self, log: Option<RunLog>, out: Outcome) -> Outcome {
        let (Some(l), Some(t)) = (log, &out.trap) else {
            return out;
        };
        let label = |f: usize| {
            let name = self.prog.insts.get(f).map(|g| &g.name);
            l.labels.get(f).or(name).cloned().unwrap_or_default()
        };
        let inner = t.calls.first().map_or(String::new(), |&(f, _)| label(f));
        let at = |&(f, o): &(usize, u32)| format!("{}:{}", label(f), self.line(o));
        let stack: Vec<String> = t.calls.iter().take(TRAP_FRAMES).map(at).collect();
        let log = Log::to(&*l.sink).at(&inner);
        cpl_base::ev!(
            log,
            Run,
            Debug,
            "trap",
            code = t.code(),
            line = self.line(self.placed(t)),
            msg = &t.msg,
            stack = stack.join(" <- "),
            depth = t.calls.len()
        );
        out
    }
}

/// How many of a trap's calls its event lists; `depth` gives how many there were.
const TRAP_FRAMES: usize = 32;
