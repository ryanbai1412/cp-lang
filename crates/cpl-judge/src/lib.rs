//! Judge profiles: what a submission meets on a judge. The compiler and
//! the flags it is built with, the platform, the stack the program gets,
//! and the source size the judge accepts.
//!
//! A file names its judge with `// judge: <name>`; a project with
//! `judge = "<name>"` under `[judge]` in the nearest `cp.toml`; a build
//! with `--judge <name>`, which wins over both. Without any, the judge is
//! `generic`. A `[judge.<name>]` table in `cp.toml` changes a profile's
//! fields, or adds a profile when it says what it `extends`.

use std::path::Path;

/// How much stack the judge gives the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stack {
    Bytes(u64),
    Unlimited,
    /// Not documented: the 8 MB Linux default is assumed.
    Unknown,
}

impl Stack {
    /// The stack the program is sure to have, `None` when unlimited.
    pub fn assured(self) -> Option<u64> {
        match self {
            Stack::Bytes(bytes) => Some(bytes),
            Stack::Unlimited => None,
            Stack::Unknown => Some(8 << 20),
        }
    }

    pub fn describe(self) -> String {
        match self {
            Stack::Bytes(bytes) => format!("{} MB stack", bytes >> 20),
            Stack::Unlimited => "unlimited stack".into(),
            Stack::Unknown => "stack not documented (8 MB assumed)".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Linux,
    Windows,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    /// The judge's name for its compiler, e.g. `GNU G++20 13.2 (64 bit, winlibs)`.
    pub title: String,
    /// The compiler command and the flags the judge builds with.
    pub compiler: String,
    pub flags: Vec<String>,
    pub os: Os,
    pub stack: Stack,
    /// The stack requested for a separate thread, or `None` to run on the main stack.
    pub thread_stack: Option<u64>,
    /// The longest source the judge accepts, in bytes.
    pub source_limit: usize,
    /// Whether the compiler has `__int128`.
    pub int128: bool,
    /// The CPU features the judge's CPUs promise (its `isa`'s row of
    /// `ISAS`), which the C++ asks for with a target pragma.
    pub cpu: Vec<String>,
    /// The judge's usual limits, for a problem that names none.
    pub time_ms: u64,
    pub memory_mb: u64,
    /// Where these facts come from, and which are unconfirmed.
    pub evidence: String,
}

/// The stack the program's thread asks for unless a profile says
/// otherwise: the judge is assumed to give that much address space.
pub const THREAD_STACK: u64 = 1 << 30;

/// The most any build writes, whatever the judge accepts: a build over it
/// fails (decision 762).
pub const HARD_BYTES: usize = 32 * 1024;

impl Profile {
    /// The longest file a build writes: the judge's limit, capped at
    /// [`HARD_BYTES`].
    pub fn limit(&self) -> usize {
        self.source_limit.min(HARD_BYTES)
    }

    /// Above 30 KiB, try the smaller rendering without optional inline hints.
    /// The actual submission limit still decides whether the result fits.
    pub fn aim(&self) -> usize {
        self.limit().min(HARD_BYTES - 2 * 1024)
    }

    /// The source size worth a warning: half the limit (decision 762).
    pub fn warn_at(&self) -> usize {
        self.limit() / 2
    }

    /// What a contestant must know when recursion is limited by the main stack.
    pub fn thread_warning(&self) -> Option<String> {
        match (self.thread_stack, self.stack) {
            (Some(_), _) | (None, Stack::Unlimited) => None,
            (None, _) if self.os == Os::Windows => Some(format!(
                "judge `{}` runs the program on the {} set by the Windows linker; deep recursion may overflow it",
                self.name,
                self.stack.describe()
            )),
            (None, _) => Some(format!(
                "judge `{}` allows no threads, so the program runs on the {} the judge gives `main`; \
                 deep recursion may overflow it",
                self.name,
                self.stack.describe()
            )),
        }
    }

    /// The command line, as the judge runs it.
    pub fn command(&self) -> String {
        let mut line = self.compiler.clone();
        for flag in &self.flags {
            line.push(' ');
            line.push_str(flag);
        }
        line
    }

    pub fn stack_text(&self) -> String {
        self.stack.describe()
    }

    /// One line for the header of the C++ written for this judge.
    pub fn stamp(&self) -> String {
        format!(
            "judge `{}`: {}; {}",
            self.name,
            self.command(),
            self.stack.describe()
        )
    }

    /// What the file uses that this judge's compiler lacks.
    pub fn unsupported(&self, cpp: &str) -> Option<String> {
        if !self.int128 && cpp.contains("__int128") {
            return Some(format!(
                "`I128` is `__int128` in C++, which the compiler of judge `{}` ({}) does not have",
                self.name, self.title
            ));
        }
        None
    }
}

/// The judge's build as this machine can run it: the compiler, the
/// judge's flags it accepts, and the ones it does not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
    pub compiler: String,
    pub flags: Vec<String>,
    /// Each judge flag this compiler rejects, and what is used instead.
    pub dropped: Vec<(String, Option<String>)>,
}

impl Profile {
    /// The compiler that builds for the judge's platform here: a MinGW
    /// cross compiler for a Windows judge when there is one.
    pub fn local_compiler(&self) -> String {
        if self.os == Os::Windows && cfg!(not(windows)) {
            let cross = "x86_64-w64-mingw32-g++";
            if accepts(cross, None) {
                return cross.into();
            }
        }
        self.compiler.clone()
    }

    /// The judge's build on this machine. A flag the compiler here rejects
    /// is dropped; a `-std=` it rejects becomes the older spelling of the
    /// same standard (`gnu++2b` for `gnu++23`) when that is accepted.
    pub fn local(&self) -> Local {
        self.local_with(self.local_compiler())
    }

    /// The judge's build as a program run on this machine: the compiler
    /// here, for a Windows judge too, with the judge's flags it accepts.
    pub fn host(&self) -> Local {
        let compiler = if accepts(&self.compiler, None) {
            self.compiler.clone()
        } else {
            "g++".into()
        };
        self.local_with(compiler)
    }

    /// The command that runs `binary` on the judge's stack. A program that
    /// runs on a thread of its own gets its stack from that thread, so only
    /// one that runs on `main` exits 125 when this machine can't give it the
    /// judge's stack (macOS caps `ulimit -s` at 64 MB).
    pub fn on_stack(&self, binary: String) -> Vec<String> {
        let refused = match self.thread_stack {
            Some(_) => ":".to_string(),
            None => format!(
                "{{ echo \"cpl: can't give the program the {} of judge \\`{}\\` here\" >&2; exit 125; }}",
                self.stack.describe(),
                self.name
            ),
        };
        let script = format!(
            "ulimit -s {} 2>/dev/null || {refused}; exec \"$0\" \"$@\"",
            self.ulimit()
        );
        vec!["sh".into(), "-c".into(), script, binary]
    }

    /// The `ulimit -s` that gives a program the judge's stack.
    pub fn ulimit(&self) -> String {
        match self.stack {
            Stack::Unlimited => "unlimited".into(),
            stack => (stack.assured().unwrap_or(8 << 20) >> 10).to_string(),
        }
    }

    fn local_with(&self, compiler: String) -> Local {
        let mut local = Local {
            compiler: compiler.clone(),
            flags: Vec::new(),
            dropped: Vec::new(),
        };
        if accepts_all(&compiler, &self.flags) {
            local.flags = self.flags.clone();
            return local;
        }
        for flag in groups(&self.flags) {
            if accepts_all(&compiler, &flag) {
                local.flags.extend(flag);
                continue;
            }
            let older = older_spelling(&flag[0])
                .filter(|older| accepts_all(&compiler, std::slice::from_ref(older)));
            local.flags.extend(older.clone());
            local.dropped.push((flag.join(" "), older));
        }
        local
    }
}

/// The flags in the units they mean something in: `-x c++` is one, and
/// so is everything from `-Wl,--whole-archive` to `-Wl,--no-whole-archive`.
fn groups(flags: &[String]) -> Vec<Vec<String>> {
    let mut groups: Vec<Vec<String>> = Vec::new();
    let mut open = false;
    let mut takes_value = false;
    for flag in flags {
        match groups.last_mut() {
            Some(last) if open || takes_value => last.push(flag.clone()),
            _ => groups.push(vec![flag.clone()]),
        }
        takes_value =
            !takes_value && matches!(flag.as_str(), "-x" | "-include" | "-I" | "-L" | "-D" | "-U");
        if flag == "-Wl,--whole-archive" {
            open = true;
        } else if flag == "-Wl,--no-whole-archive" {
            open = false;
        }
    }
    groups
}

fn older_spelling(flag: &str) -> Option<String> {
    let std = flag.strip_prefix("-std=")?;
    let (dialect, year) = std.split_at(std.find("++")? + 2);
    let older = match year {
        "26" => "2c",
        "23" => "2b",
        "20" => "2a",
        "17" => "1z",
        _ => return None,
    };
    Some(format!("-std={dialect}{older}"))
}

fn accepts(compiler: &str, flag: Option<&str>) -> bool {
    let flags: Vec<String> = flag.into_iter().map(String::from).collect();
    accepts_all(compiler, &flags)
}

type ProbeKey = (String, Vec<String>);

/// Each compiler and flags asked about this run, with its answer. A probe
/// that panicked leaves the answers already kept still true, so a poisoned
/// lock is taken as it is.
fn probes() -> std::sync::MutexGuard<'static, std::collections::HashMap<ProbeKey, bool>> {
    use std::sync::{Mutex, OnceLock, PoisonError};
    static SEEN: OnceLock<Mutex<std::collections::HashMap<ProbeKey, bool>>> = OnceLock::new();
    SEEN.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Whether `compiler` builds and links an empty program with `flags`.
/// Asked once per compiler and flags.
fn accepts_all(compiler: &str, flags: &[String]) -> bool {
    let key = (compiler.to_string(), flags.to_vec());
    if let Some(&seen) = probes().get(&key) {
        return seen;
    }
    // A yes is kept across runs, so `cpl test` and `cpl stress` don't build two
    // probe programs on every start; `CPL_JUDGE_PROBE_DIR=` (empty) keeps nothing.
    let memo = match cpl_env::JUDGE_PROBE_DIR.raw() {
        Some(dir) if dir.is_empty() => None,
        Some(dir) => Some(std::path::PathBuf::from(dir)),
        None => Some(std::env::temp_dir().join("cpl-cache").join("judge-probes")),
    };
    let ok = probe(compiler, flags, memo.as_deref());
    probes().insert(key, ok);
    ok
}

/// Builds an empty program with `flags`. With `memo`, a yes is kept there,
/// keyed by the compiler's path, size and mtime, the flags and the system
/// headers' key, so other processes in the same gate skip the build. A no
/// is never kept: the probe runs again.
fn probe(compiler: &str, flags: &[String], memo: Option<&Path>) -> bool {
    let key = (compiler.to_string(), flags.to_vec());
    let marker = memo.and_then(|memo| {
        let path = which(compiler)?;
        let meta = std::fs::metadata(&path).ok()?;
        let modified = meta
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?;
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (
            path,
            meta.len(),
            modified.as_nanos(),
            flags,
            cpl_env::CXX_SYSTEM_KEY.text(),
        )
            .hash(&mut hasher);
        Some(memo.join(format!("{:016x}", hasher.finish())))
    });
    if marker.as_ref().is_some_and(|m| m.is_file()) {
        return true;
    }
    let dir = std::env::temp_dir().join(format!("cpl-judge-probe-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let main = dir.join("main.cpp");
    let _ = std::fs::write(&main, "int main() { return 0; }\n");
    let mut command = std::process::Command::new(compiler);
    command
        .args(flags)
        .arg(&main)
        .arg("-o")
        .arg(dir.join(format!("probe{}", hash(&key))));
    // -Werror: a flag the compiler only warns about does nothing.
    command
        .arg("-Werror")
        .stderr(std::process::Stdio::null())
        .stdout(std::process::Stdio::null());
    let ok = command.status().is_ok_and(|status| status.success());
    if let (true, Some(marker)) = (ok, marker) {
        if let Some(memo) = marker.parent() {
            let _ = std::fs::create_dir_all(memo);
        }
        let _ = std::fs::write(marker, "");
    }
    ok
}

/// Where `compiler` resolves: itself if it names a path, else the first
/// executable of that name on PATH.
fn which(compiler: &str) -> Option<std::path::PathBuf> {
    if compiler.contains('/') {
        return std::fs::canonicalize(compiler).ok();
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(compiler))
        .find(|path| path.is_file())
        .and_then(|path| std::fs::canonicalize(path).ok())
}

fn hash(key: &(String, Vec<String>)) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

fn profile(
    name: &str,
    title: &str,
    command: &str,
    os: Os,
    stack: Stack,
    source_limit: usize,
    evidence: &str,
) -> Profile {
    let mut words = command.split_whitespace().map(String::from);
    Profile {
        name: name.into(),
        title: title.into(),
        compiler: words.next().unwrap_or_default(),
        flags: words.collect(),
        os,
        stack,
        thread_stack: (os != Os::Windows).then_some(THREAD_STACK),
        source_limit,
        int128: true,
        cpu: cpu_of(ISAS[0].0),
        time_ms: 2000,
        memory_mb: 256,
        evidence: evidence.into(),
    }
}

impl Profile {
    fn limits(mut self, time_ms: u64, memory_mb: u64) -> Profile {
        (self.time_ms, self.memory_mb) = (time_ms, memory_mb);
        self
    }
}

/// The profiles cpl knows, `generic` first.
pub fn builtins() -> Vec<Profile> {
    const KB: usize = 1024;
    const MB: u64 = 1 << 20;
    vec![
        profile(
            "generic",
            "C++17 with g++",
            "g++ -std=c++17 -O2",
            Os::Linux,
            Stack::Bytes(8 * MB),
            64 * KB,
            "the floor most judges clear: C++17, the 8 MB Linux default stack, a 64 KB source, 2 s and \
             256 MB",
        ),
        profile(
            "codeforces",
            "GNU G++20 13.2 (64 bit, winlibs)",
            "g++ -std=c++20 -O2 -DONLINE_JUDGE -static -Wl,--stack=268435456",
            Os::Windows,
            Stack::Bytes(256 * MB),
            64 * KB,
            "unconfirmed: the Codeforces compiler list and its 256 MB stack link flag are behind a \
             browser check; 2 s and 256 MB are the usual statement limits",
        ),
        profile(
            "atcoder",
            "C++23 (GCC 15.2.0)",
            "g++ -std=gnu++23 -O2 -Wall -Wextra -DONLINE_JUDGE -DATCODER -DNOMINMAX -march=native \
             -fconstexpr-depth=1024 -fconstexpr-loop-limit=524288 -fconstexpr-ops-limit=2097152 \
             -fmodules -ftrivial-auto-var-init=zero -pthread",
            Os::Linux,
            Stack::Unknown,
            512 * KB,
            "the compile command is from AtCoder's language list (the flags that change what \
             compiles; its library and link flags are left out); 2 s and 1024 MB are the usual \
             statement limits; the 512 KiB source limit and the stack are unconfirmed",
        )
        .limits(2000, 1024),
        profile(
            "cses",
            "C++17 (g++ 13.3.0)",
            "g++ -std=c++17 -O2 -Wall",
            Os::Linux,
            Stack::Unknown,
            128 * KB,
            "compiler, flags and the 128 kB source limit are from cses.fi/howto; 1 s and 512 MB are \
             the problem set's limits; the stack is not documented",
        )
        .limits(1000, 512),
        profile(
            "icpc",
            "DOMjudge's default C++ (g++)",
            "g++ -x c++ -Wall -O2 -static -pipe",
            Os::Linux,
            Stack::Unlimited,
            256 * KB,
            "DOMjudge's default build script, its runguard (stack unlimited) and its default \
             256 KB source limit; a contest's own image sets the g++ version and so the default \
             standard",
        )
        .limits(2000, 2048),
        profile(
            "kattis",
            "C++ (g++ 15.2.0)",
            "g++ -g -O2 -std=gnu++23 -static -lrt -Wl,-u,_IO_wfile_doallocate -Wl,--whole-archive \
             -lpthread -Wl,--no-whole-archive",
            Os::Linux,
            Stack::Unknown,
            128 * KB,
            "the compile command is from Kattis' C++ page; the stack and the 128 KB source limit \
             are unconfirmed",
        )
        .limits(2000, 1024),
        profile(
            "dmoj",
            "C++17 (g++)",
            "g++ -Wall -DONLINE_JUDGE -O2 -lm -march=native -std=c++17 -s",
            Os::Linux,
            Stack::Unlimited,
            64 * KB,
            "DMOJ's judge-server: the command is its GCC executor's, the sandbox sets RLIMIT_STACK \
             unlimited and RLIMIT_NPROC 0, so the thread runner falls back to `main` on that unlimited \
             stack; the g++ version, the 64 KB source limit and 2 s / 256 MB are a site's own",
        ),
        profile(
            "usaco",
            "C++17 (g++)",
            "g++ -std=c++17 -O2 -Wall",
            Os::Linux,
            Stack::Unlimited,
            64 * KB,
            "usaco.guide: C++17 with -O2 -Wall on Linux, about 2 s and 256 MB, no stack limit \
             beyond memory, standard input and output; the exact command, the g++ version and the source limit are \
             unconfirmed (usaco.org was not reachable)",
        ),
    ]
}

/// The built-in profile called `name`.
pub fn builtin(name: &str) -> Option<Profile> {
    builtins().into_iter().find(|p| p.name == name)
}

/// The judge a file names with `// judge: <name>`.
pub fn named_in(source: &str) -> Option<&str> {
    source
        .lines()
        .find_map(|line| line.trim().strip_prefix("// judge:"))
        .map(str::trim)
}

/// The built-in judge a file is for: the one it names, else `generic`. What a build reads
/// when no project config or command line chooses.
pub fn of(source: &str) -> Option<Profile> {
    builtin(named_in(source).unwrap_or("generic"))
}

/// The judge a build of `path` (whose text is `source`) is for. `chosen`
/// is the name given on the command line.
pub fn resolve(path: &Path, source: &str, chosen: Option<&str>) -> Result<Profile, String> {
    let project = project(path);
    let config = project_config(path)?;
    let (name, from) = match (chosen, named_in(source), &config.default) {
        (Some(name), _, _) => (name.to_string(), "`--judge`".to_string()),
        (None, Some(name), _) => (name.to_string(), "the `// judge:` line".to_string()),
        (None, None, Some(name)) => {
            let file = project
                .as_ref()
                .map(|(f, _)| f.display().to_string())
                .unwrap_or_default();
            (name.clone(), format!("`{file}`"))
        }
        (None, None, None) => ("generic".to_string(), String::new()),
    };
    config.profile(&name).ok_or_else(|| {
        let known: Vec<String> = config.names();
        format!(
            "{from} names judge `{name}`, which is not one of: {}",
            known.join(", ")
        )
    })
}

/// The `[judge]` part of the nearest `cp.toml` above `path`.
pub fn project_config(path: &Path) -> Result<Config, String> {
    match project(path) {
        Some((file, text)) => Config::parse(&text).map_err(|e| format!("{}: {e}", file.display())),
        None => Ok(Config::default()),
    }
}

/// The nearest `cp.toml` above `path`, and its text.
fn project(path: &Path) -> Option<(std::path::PathBuf, String)> {
    let start = path.parent()?;
    let start = if start.as_os_str().is_empty() {
        Path::new(".")
    } else {
        start
    };
    let read = &mut |f: &Path| std::fs::read_to_string(f).ok();
    cpl_config::find_map(start, read, |dir, text| {
        Some((dir.join(cpl_config::FILE), text.to_string()))
    })
}

/// The `[judge]` part of a `cp.toml`.
#[derive(Default, Debug)]
pub struct Config {
    pub default: Option<String>,
    /// Each `[judge.<name>]` table, in order: its name and its keys.
    pub tables: Vec<(String, Vec<(String, Value)>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Str(String),
    Int(u64),
    Bool(bool),
    List(Vec<String>),
}

impl Config {
    /// Reads `[judge]` and `[judge.<name>]`; other tables are not ours.
    pub fn parse(text: &str) -> Result<Config, String> {
        enum Table {
            Other,
            Judge,
            Profile(String, Vec<(String, Value)>),
        }
        let mut config = Config::default();
        let mut table = Table::Other;
        for (at, line) in text.lines().enumerate() {
            let line = cpl_config::strip_comment(line).trim();
            if line.is_empty() {
                continue;
            }
            let err = |message: String| format!("line {}: {message}", at + 1);
            if let Some(head) = line.strip_prefix('[') {
                let head = head
                    .strip_suffix(']')
                    .ok_or_else(|| err("a table header ends with `]`".into()))?;
                let head = head.trim();
                let next = if head == "judge" {
                    Table::Judge
                } else if let Some(name) = head.strip_prefix("judge.") {
                    Table::Profile(name.trim().trim_matches('"').to_string(), Vec::new())
                } else {
                    Table::Other
                };
                if let Table::Profile(name, keys) = std::mem::replace(&mut table, next) {
                    config.tables.push((name, keys));
                }
                continue;
            }
            if let Table::Other = table {
                continue;
            }
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| err(format!("`{line}` is not `key = value`")))?;
            let key = key.trim().to_string();
            let value = parse_value(value.trim()).map_err(&err)?;
            match &mut table {
                Table::Other => {}
                Table::Judge if key == "judge" => match value {
                    Value::Str(name) => config.default = Some(name),
                    _ => return Err(err("`judge` is a profile's name in quotes".into())),
                },
                Table::Judge => {
                    return Err(err(format!(
                        "`[judge]` has `judge = \"<name>\"`, not `{key}`"
                    )))
                }
                Table::Profile(_, keys) => {
                    check_key(&key, &value).map_err(&err)?;
                    keys.push((key, value));
                }
            }
        }
        if let Table::Profile(name, keys) = table {
            config.tables.push((name, keys));
        }
        for (name, keys) in &config.tables {
            if builtin(name).is_none() && !keys.iter().any(|(k, _)| k == "extends") {
                return Err(format!(
                    "`[judge.{name}]` is not a built-in profile, so it says which one it `extends`"
                ));
            }
        }
        Ok(config)
    }

    /// Every profile's name: the built-in ones, then the project's own.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = builtins().into_iter().map(|p| p.name).collect();
        for (name, _) in &self.tables {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        names
    }

    /// The profile called `name`, with the project's changes.
    pub fn profile(&self, name: &str) -> Option<Profile> {
        let mut profile = self.profile_within(name, 0)?;
        // The emitted entry point selects the main stack at compile time on Windows,
        // including for a profile that inherits a Linux judge's thread settings.
        if profile.os == Os::Windows {
            profile.thread_stack = None;
        }
        Some(profile)
    }

    fn profile_within(&self, name: &str, depth: usize) -> Option<Profile> {
        if depth > 16 {
            return None;
        }
        let keys: Vec<&(String, Value)> = self
            .tables
            .iter()
            .filter(|(n, _)| n == name)
            .flat_map(|(_, keys)| keys)
            .collect();
        let base = keys.iter().find_map(|(k, v)| match (k.as_str(), v) {
            ("extends", Value::Str(base)) if base != name => Some(base.clone()),
            _ => None,
        });
        let mut profile = match base {
            Some(base) => self.profile_within(&base, depth + 1)?,
            None => builtin(name)?,
        };
        if profile.name != name {
            profile.name = name.to_string();
            profile.evidence = format!("this project's `cp.toml`, from `{}`", profile.evidence);
        } else if !keys.is_empty() {
            profile.evidence = format!("changed by this project's `cp.toml`; {}", profile.evidence);
        }
        for (key, value) in keys {
            apply(&mut profile, key, value);
        }
        Some(profile)
    }
}

/// Each `isa` a profile may name and the CPU features it promises:
/// every x86-64 judge CPU since Nehalem has `popcnt`, so `popcount` is one
/// instruction on any of them; `avx2` is x86-64-v3's AVX2 with the bit
/// instructions every such CPU has, so `clz` and `ctz` are one too; and
/// `unknown` (CPUs not known, or not x86) promises nothing (decision 586).
pub const ISAS: &[(&str, &[&str])] = &[
    ("x86-64", &["popcnt"]),
    ("avx2", &["avx2", "bmi", "bmi2", "lzcnt", "popcnt"]),
    ("unknown", &[]),
];

/// The CPU features of `isa`'s row of `ISAS`, the default row's when no
/// row has that name.
fn cpu_of(isa: &str) -> Vec<String> {
    let (_, cpu) = ISAS
        .iter()
        .find(|(name, _)| *name == isa)
        .unwrap_or(&ISAS[0]);
    cpu.iter().map(|f| f.to_string()).collect()
}

const KEYS: &[(&str, &str)] = &[
    ("extends", "a profile's name in quotes"),
    ("title", "text in quotes"),
    ("compiler", "a command in quotes"),
    ("flags", "a list of flags in quotes"),
    ("os", "\"linux\" or \"windows\""),
    ("stack_mb", "a whole number of MB, or \"unlimited\""),
    (
        "thread_stack_mb",
        "a whole number of MB, 0 for a judge that allows no threads",
    ),
    ("source_kb", "a whole number of KB"),
    ("int128", "true or false"),
    ("isa", "\"x86-64\", \"avx2\" or \"unknown\""),
    ("time_ms", "a whole number of milliseconds"),
    ("memory_mb", "a whole number of MB"),
];

fn check_key(key: &str, value: &Value) -> Result<(), String> {
    let Some((_, wants)) = KEYS.iter().find(|(k, _)| *k == key) else {
        let keys: Vec<&str> = KEYS.iter().map(|(k, _)| *k).collect();
        return Err(format!(
            "a judge has no `{key}`; its keys are {}",
            keys.join(", ")
        ));
    };
    let fits = matches!(
        (key, value),
        ("extends" | "title" | "compiler", Value::Str(_))
            | ("flags", Value::List(_))
            | ("os", Value::Str(_))
            | ("stack_mb" | "thread_stack_mb", Value::Int(_))
            | ("source_kb", Value::Int(_))
            | ("int128", Value::Bool(_))
            | ("isa", Value::Str(_))
            | ("time_ms" | "memory_mb", Value::Int(_))
    ) || matches!((key, value), ("stack_mb", Value::Str(s)) if s == "unlimited");
    let fits = fits
        && !matches!((key, value), ("os", Value::Str(s)) if s != "linux" && s != "windows")
        && !matches!((key, value), ("isa", Value::Str(s)) if !ISAS.iter().any(|(isa, _)| isa == s));
    match fits {
        true => Ok(()),
        false => Err(format!("`{key}` is {wants}")),
    }
}

fn apply(profile: &mut Profile, key: &str, value: &Value) {
    match (key, value) {
        ("title", Value::Str(s)) => profile.title = s.clone(),
        ("compiler", Value::Str(s)) => profile.compiler = s.clone(),
        ("flags", Value::List(flags)) => profile.flags = flags.clone(),
        ("os", Value::Str(s)) => {
            profile.os = if s == "windows" {
                Os::Windows
            } else {
                Os::Linux
            }
        }
        ("stack_mb", Value::Int(mb)) => profile.stack = Stack::Bytes(mb << 20),
        ("stack_mb", Value::Str(_)) => profile.stack = Stack::Unlimited,
        ("thread_stack_mb", Value::Int(mb)) => profile.thread_stack = (*mb > 0).then(|| mb << 20),
        ("source_kb", Value::Int(kb)) => profile.source_limit = (*kb as usize) * 1024,
        ("int128", Value::Bool(b)) => profile.int128 = *b,
        ("isa", Value::Str(s)) => profile.cpu = cpu_of(s),
        ("time_ms", Value::Int(ms)) => profile.time_ms = *ms,
        ("memory_mb", Value::Int(mb)) => profile.memory_mb = *mb,
        _ => {}
    }
}

fn parse_value(text: &str) -> Result<Value, String> {
    if let Some(inner) = text.strip_prefix('[') {
        let inner = inner
            .strip_suffix(']')
            .ok_or("a list is `[\"a\", \"b\"]` on one line")?;
        let mut items = Vec::new();
        for item in inner.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            match parse_value(item)? {
                Value::Str(s) => items.push(s),
                _ => return Err("a list holds strings in quotes".into()),
            }
        }
        return Ok(Value::List(items));
    }
    if let Some(inner) = text.strip_prefix('"') {
        let inner = inner.strip_suffix('"').ok_or("a string ends with `\"`")?;
        return Ok(Value::Str(inner.to_string()));
    }
    match text {
        "true" => return Ok(Value::Bool(true)),
        "false" => return Ok(Value::Bool(false)),
        _ => {}
    }
    text.replace('_', "")
        .parse()
        .map(Value::Int)
        .map_err(|_| format!("`{text}` is not a string, a number, true, false or a list"))
}

/// How a judge's problem page lays out its statement, for `cpl fetch`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    /// `<div class="input">` / `"output"` samples under a `problem-statement` header.
    Classed,
    /// `<h3>Sample Input n</h3>` headings in a `lang-en` span.
    Headed,
    /// A `<p>Input:</p>` / `<p>Output:</p>` label before each sample.
    Labelled,
}

/// What `cpl fetch` reads off a judge's site.
#[derive(Debug)]
pub struct Site {
    /// The built-in profile a fetched file names in `// judge:`.
    pub profile: &'static str,
    /// The site's name in messages.
    pub title: &'static str,
    /// Its host, which a mirror's is a subdomain of.
    pub domain: &'static str,
    pub layout: Layout,
    /// The url parts a contest's id follows; empty when the site has none.
    pub contest_keys: &'static [&'static str],
    /// The part after a contest's id that lists its problems.
    pub problem_list: &'static str,
    /// Whether the list is at that part rather than at the contest's own url.
    pub list_apart: bool,
    /// The part after a contest's id that a problem's id follows.
    pub problem_part: &'static str,
    /// The markers around a statement's output section.
    pub output_section: (&'static str, &'static str),
    /// Whether an input section may say the input holds several test cases.
    pub states_multitest: bool,
    /// Whether a problem is named by its url's id (`cses1068`), not its letter.
    pub named_by_id: bool,
}

/// The judges `cpl fetch` knows.
pub const SITES: &[Site] = &[
    Site {
        profile: "codeforces",
        title: "Codeforces",
        domain: "codeforces.com",
        layout: Layout::Classed,
        contest_keys: &["contest", "gym"],
        problem_list: "problems",
        list_apart: false,
        problem_part: "problem",
        output_section: ("class=\"output-specification\"", "class=\"sample-tests\""),
        states_multitest: true,
        named_by_id: false,
    },
    Site {
        profile: "atcoder",
        title: "AtCoder",
        domain: "atcoder.jp",
        layout: Layout::Headed,
        contest_keys: &["contests"],
        problem_list: "tasks",
        list_apart: true,
        problem_part: "tasks",
        output_section: ("<h3>Output</h3>", "<h3>Sample Input"),
        states_multitest: false,
        named_by_id: false,
    },
    Site {
        profile: "cses",
        title: "CSES",
        domain: "cses.fi",
        layout: Layout::Labelled,
        contest_keys: &[],
        problem_list: "problems",
        list_apart: false,
        problem_part: "task",
        output_section: ("<h1 id=\"output\">", "<h1"),
        states_multitest: false,
        named_by_id: true,
    },
];

/// The site whose page `url` is.
pub fn site_of(url: &str) -> Option<&'static Site> {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    SITES.iter().find(|site| {
        host == site.domain
            || host
                .strip_suffix(site.domain)
                .is_some_and(|sub| sub.ends_with('.'))
    })
}

/// The first line of `g++ --version`, when there is a `g++` here.
pub fn gxx_version() -> Option<String> {
    std::process::Command::new("g++")
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.lines().next().map(|l| l.trim().to_string()))
        .filter(|l| !l.is_empty())
}

#[cfg(test)]
mod tests;
