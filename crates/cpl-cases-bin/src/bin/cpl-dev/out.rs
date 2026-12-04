//! The bounded JSON-lines output every `cpl-dev` dump shares (signals.md 1a): a `cpl-id/1`
//! record first, at most `limit` records, then a `cpl-end/1` record with the counts and the
//! command that shows more. `--text` prints the same records for a person, after `[id] `.
use crate::log::quote;

pub struct Out {
    pub json: bool,
    limit: usize,
    printed: usize,
    dropped: usize,
}

impl Out {
    /// Prints the id record.
    pub fn new(args: &[String], limit: usize) -> Out {
        let json = !args.iter().any(|a| a == "--text");
        println!("{}", id_line(args, json));
        Out {
            json,
            limit,
            printed: 0,
            dropped: 0,
        }
    }

    /// Whether one more record fits; counts it as printed or dropped.
    pub fn room(&mut self) -> bool {
        let fits = self.printed < self.limit;
        match fits {
            true => self.printed += 1,
            false => self.dropped += 1,
        }
        fits
    }

    pub fn dropped(&self) -> usize {
        self.dropped
    }

    /// The end record, with `extra` (each a name and a JSON value) after the counts.
    pub fn end(&self, extra: &[(&str, String)], next: &str) {
        let (p, d, l) = (self.printed, self.dropped, self.limit);
        if !self.json {
            let extra: Vec<String> = extra.iter().map(|(k, v)| format!(" {k}={v}")).collect();
            return println!(
                "[end] {p} records, {d} dropped (limit {l}){} {next}",
                extra.concat()
            );
        }
        let extra: Vec<String> = (extra.iter())
            .map(|(k, v)| format!(",{}:{v}", quote(k)))
            .collect();
        println!(
            "{{\"schema\":\"cpl-end/1\",\"records\":{p},\"dropped\":{d},\"limit\":{l}{},\"next\":{}}}",
            extra.concat(),
            quote(next)
        );
    }
}

/// The `cpl-id/1` record every `cpl-dev` output starts with (signals.md 3.1): the build, the
/// checkout, profile and rustc it was built from, the input file and its bytes' hash, and the
/// arguments. `--text` prints the same record after `[id] `.
pub fn id_line(args: &[String], json: bool) -> String {
    let file = crate::cli::file(args);
    let input = (file.and_then(|f| std::fs::read(f).ok()))
        .map_or("null".into(), |b| quote(&format!("{:016x}", fnv(&b))));
    let config: Vec<&str> = (args.iter())
        .filter(|a| Some(*a) != file)
        .map(String::as_str)
        .collect();
    let line = format!(
        "{{\"schema\":\"cpl-id/1\",\"build\":{},\"root\":{},\"profile\":{},\"rustc\":{},\"file\":{},\"input\":{input},\"config\":{}}}",
        quote(env!("CPL_BUILD_ID")),
        quote(env!("CPL_BUILD_ROOT")),
        quote(env!("CPL_BUILD_PROFILE")),
        quote(env!("CPL_BUILD_RUSTC")),
        file.map_or("null".into(), |f| quote(f)),
        quote(&config.join(" "))
    );
    match json {
        true => line,
        false => format!("[id] {line}"),
    }
}

/// FNV-1a over `bytes`: an input's identity, not a security hash.
pub fn fnv(bytes: impl AsRef<[u8]>) -> u64 {
    let bytes = bytes.as_ref();
    (bytes.iter()).fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// `--limit N`, or `default`; `None` for a value that is not a count.
pub fn limit(args: &[String], default: usize) -> Option<usize> {
    match args.iter().position(|a| a == "--limit") {
        None => Some(default),
        Some(i) => args.get(i + 1)?.parse().ok(),
    }
}
