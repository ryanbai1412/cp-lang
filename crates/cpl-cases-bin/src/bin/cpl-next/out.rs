//! The bounded JSON-lines output every `cpl-next` dump shares (signals.md 1a): a `cpl-id/1`
//! record first, at most `limit` records, then a `cpl-end/1` record with the counts and the
//! command that shows more. `--text` prints the same records for a person, and no id.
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
        if json {
            let id = env!("CPL_BUILD_ID");
            println!("{{\"schema\":\"cpl-id/1\",\"build\":\"{id}\"}}");
        }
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

/// `--limit N`, or `default`; `None` for a value that is not a count.
pub fn limit(args: &[String], default: usize) -> Option<usize> {
    match args.iter().position(|a| a == "--limit") {
        None => Some(default),
        Some(i) => args.get(i + 1)?.parse().ok(),
    }
}
