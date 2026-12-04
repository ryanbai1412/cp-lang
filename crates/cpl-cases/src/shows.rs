//! The finding a program's run shows, shared by `reduce` (keep while it shows) and `bisect`
//! (`cpl-cases shows`: the first commit whose build shows it): from `(--has TEXT | --origin AT |
//! --differ ON) [--exit N] [--on interp|engine|cpp|release] --bin HARNESS`.
use crate::run;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// A backend's name and the harness flags that select it.
pub type Backend<'a> = (&'a str, &'static [&'static str]);

fn backend(on: &str) -> Option<Backend<'_>> {
    let flags: &'static [&'static str] = match on {
        "interp" => &["--raw"],
        "engine" => &[],
        "cpp" => &["--cpp"],
        "release" => &["--cpp", "--release"],
        _ => return None,
    };
    Some((on, flags))
}

/// The run on `on` says `has` and exits `exit`, a check reports a diagnostic the compiler line
/// `origin` made, or it runs cleanly on both `on` and `differ` and prints differently; with
/// `allowed`, it also prints no diagnostic code outside it.
pub struct Finding<'a> {
    pub bin: &'a str,
    pub has: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub exit: Option<i32>,
    pub on: Backend<'a>,
    pub differ: Option<Backend<'a>>,
    /// `--opt-limit N`: each compiling backend runs only the optimizer's first N transforms.
    pub limit: Option<&'a str>,
    pub probe: PathBuf,
    pub allowed: Option<BTreeSet<String>>,
}

impl<'a> Finding<'a> {
    /// The finding `args` name, run by writing each program to `probe`; or the usage error.
    pub fn parse(args: &'a [String], probe: PathBuf) -> Result<Self, String> {
        let after = |flag: &str| {
            let i = args.iter().position(|a| a == flag)?;
            args.get(i + 1).map(String::as_str)
        };
        let bin = after("--bin").ok_or("needs --bin HARNESS")?;
        let has = after("--has");
        let origin = after("--origin");
        let exit = match after("--exit").map(str::parse) {
            Some(Ok(n)) => Some(n),
            Some(Err(_)) => return Err("--exit takes a number".into()),
            None => None,
        };
        let on = backend(after("--on").unwrap_or("interp"));
        let on = on.ok_or("--on takes interp, engine or cpp")?;
        let differ = match after("--differ").map(backend) {
            Some(Some(d)) if d.0 != on.0 => Some(d),
            Some(_) => return Err("--differ names interp, engine or cpp, not --on".into()),
            None if has.is_none() && origin.is_none() => {
                return Err("needs --has TEXT, --origin AT or --differ ON".into())
            }
            None => None,
        };
        let limit = after("--opt-limit");
        let allowed = None;
        Ok(Finding {
            bin,
            has,
            origin,
            exit,
            on,
            differ,
            limit,
            probe,
            allowed,
        })
    }

    /// `text`'s run on `flags`.
    pub fn run(&self, text: &str, flags: &[&str]) -> run::Ran {
        crate::artifact::write(&self.probe, text).expect("the probe's folder is writable");
        let mut cmd = std::process::Command::new(self.bin);
        cmd.arg(&self.probe).args(flags);
        if let Some(n) = self.limit.filter(|_| flags != ["--raw"]) {
            cmd.args(["--opt-limit", n]);
        }
        run::run_within(cmd, b"", run::LIMIT)
    }

    /// Whether `text`'s run shows the finding.
    pub fn shown(&self, text: &str) -> bool {
        let r = self.run(text, self.on.1);
        let out = format!("{}{}", r.stdout, r.stderr);
        let fresh = |c: &&str| self.allowed.as_ref().is_some_and(|a| !a.contains(*c));
        let says = self.exit.is_none_or(|e| r.status == Some(e))
            && self.has.is_none_or(|h| out.contains(h))
            && !crate::reduce::codes(&out).iter().any(fresh);
        let made = || {
            let c = self.run(text, &["--check", "--json"]);
            self.origin.is_none_or(|at| made_by(&c.stdout, at))
        };
        says && made()
            && self.differ.is_none_or(|(_, o)| {
                let d = self.run(text, o);
                r.status == Some(0) && d.status == Some(0) && d.stdout != r.stdout
            })
    }

    /// Only the diagnostic codes `text`'s run prints may appear from now on.
    pub fn allow_only(&mut self, text: &str) {
        let r = self.run(text, self.on.1);
        let out = format!("{}{}", r.stdout, r.stderr);
        let codes = crate::reduce::codes(&out).into_iter().map(String::from);
        self.allowed = Some(codes.collect());
    }

    pub fn cxx(&self) -> bool {
        let built = |on: &str| on == "cpp" || on == "release";
        built(self.on.0) || self.differ.is_some_and(|d| built(d.0))
    }
}

/// The first of transforms `0..n` whose run shows a finding, when running none doesn't and
/// running all does: `shows(k)` runs the first `k`.
pub fn first_breaking(n: usize, shows: &mut dyn FnMut(usize) -> bool) -> usize {
    let (mut clean, mut broken) = (0, n);
    while broken - clean > 1 {
        let mid = clean + (broken - clean) / 2;
        match shows(mid) {
            true => broken = mid,
            false => clean = mid,
        }
    }
    broken - 1
}

/// Whether a `--json` diagnostic in `out` came from compiler line `at` (`oblige.rs:42`, or
/// any suffix of its `origin`).
fn made_by(out: &str, at: &str) -> bool {
    (out.lines())
        .filter_map(|l| cpl_json::parse(l).ok())
        .any(|d| {
            d.get("origin")
                .and_then(|o| o.as_str())
                .is_some_and(|o| o.ends_with(at))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split(' ').map(String::from).collect()
    }

    #[test]
    fn a_finding_needs_a_text_or_a_second_backend_other_than_its_own() {
        let p = PathBuf::from("p.cp");
        let ok = args("f.cp --differ cpp --bin h");
        let f = Finding::parse(&ok, p.clone()).unwrap();
        assert_eq!(
            (f.on.0, f.differ.map(|d| d.0), f.cxx()),
            ("interp", Some("cpp"), true)
        );
        for bad in [
            "f.cp --bin h",
            "f.cp --differ interp --bin h",
            "f.cp --has E0606",
            "f.cp --exit 1 --bin h",
        ] {
            assert!(Finding::parse(&args(bad), p.clone()).is_err(), "{bad}");
        }
        assert!(Finding::parse(&args("f.cp --origin oblige.rs:9 --bin h"), p.clone()).is_ok());
        let e = args("f.cp --has E0606 --exit x --bin h");
        assert_eq!(
            Finding::parse(&e, p).err().unwrap(),
            "--exit takes a number"
        );
    }

    #[test]
    fn the_first_breaking_transform_is_found_in_a_log_of_runs() {
        for planted in [0, 1, 50, 111] {
            let mut tried = 0;
            let k = first_breaking(112, &mut |n| {
                tried += 1;
                n > planted
            });
            assert_eq!(k, planted);
            assert!(tried <= 7, "{planted}: {tried} runs");
        }
    }

    #[test]
    fn an_origin_matches_the_end_of_a_diagnostics_compiler_line() {
        let out =
            "{\"code\":\"E0606\",\"origin\":\"crates/cpl-check/src/oblige.rs:42\"}\nnot json\n";
        assert!(made_by(out, "oblige.rs:42"));
        assert!(!made_by(out, "oblige.rs:4"));
        assert!(!made_by("{\"code\":\"E1\"}", "oblige.rs:42"));
    }
}
