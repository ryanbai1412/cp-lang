//! `cpl-next dump FILE [--item GLOB] [--stage S] [--diff] [--limit N] [--text]`: each fn whose
//! label matches GLOB, after each stage (or only S), as `cpl-dump/1` JSON lines between a
//! `cpl-id/1` and a `cpl-end/1` record (signals.md 1a, 4.3). A fn's stages are adjacent, in
//! pipeline order. `--diff` gives each later stage only the lines it changed, and leaves out a
//! stage that changed nothing.
use crate::cli::{self, code, file};
use crate::log::{exit, glob, quote};
use cpl_next::IrStage;

const STAGES: [(&str, IrStage); 4] = [
    ("raw", IrStage::Raw),
    ("owned", IrStage::Owned),
    ("canonical", IrStage::Canonical),
    ("optimized", IrStage::Optimized),
];
const LIMIT: usize = 200;

pub fn main(args: &[String]) {
    let value = |f: &str| (args.iter().position(|a| a == f)).map(|i| args.get(i + 1));
    let usage = || -> ! {
        eprintln!("usage: cpl-next dump FILE [--item GLOB] [--stage raw|owned|canonical|optimized] [--diff] [--limit N] [--text]");
        exit(2)
    };
    let stages: Vec<_> = match value("--stage") {
        None => STAGES.to_vec(),
        Some(s) => match STAGES.iter().find(|(n, _)| Some(&n.to_string()) == s) {
            Some(st) => vec![*st],
            None => usage(),
        },
    };
    let item = match value("--item") {
        None => "*".to_string(),
        Some(Some(g)) => g.clone(),
        Some(None) => usage(),
    };
    let limit = match value("--limit") {
        None => LIMIT,
        Some(n) => n.and_then(|n| n.parse().ok()).unwrap_or_else(|| usage()),
    };
    let Some(path) = file(args) else { usage() };
    let session = crate::cmd::disk_session(args, path);
    let mut by_stage = Vec::new();
    for (name, stage) in &stages {
        match session.dump(path, *stage) {
            Ok(fs) => by_stage.push((*name, fs)),
            Err(ds) => {
                ds.iter().for_each(|d| println!("{}", cli::shown(d, args)));
                exit(code(session.verdict(path)));
            }
        }
    }
    let mut out = Out {
        json: !args.iter().any(|a| a == "--text"),
        limit,
        printed: 0,
        dropped: 0,
    };
    out.id();
    let mut items: Vec<&str> = (by_stage.iter())
        .flat_map(|(_, fs)| fs.iter().map(|f| f.item.as_str()))
        .filter(|i| glob(&item, i))
        .collect();
    items.sort();
    items.dedup();
    let diff = args.iter().any(|a| a == "--diff");
    for it in &items {
        let mut before: Option<&str> = None;
        for (stage, fs) in &by_stage {
            let now = fs.iter().find(|f| f.item == *it).map(|f| f.text.as_str());
            match (diff, before, now) {
                (true, Some(b), Some(n)) if b == n => {}
                (true, Some(b), Some(n)) => out.record(it, stage, "diff", &changed(b, n)),
                (_, _, Some(n)) => out.record(
                    it,
                    stage,
                    "ir",
                    &n.lines().map(String::from).collect::<Vec<_>>(),
                ),
                (_, Some(_), None) => out.record(it, stage, "gone", &[]),
                (_, None, None) => {}
            }
            before = now.or(before);
        }
    }
    out.end(items.len(), &item, &by_stage);
}

struct Out {
    json: bool,
    limit: usize,
    printed: usize,
    dropped: usize,
}

impl Out {
    fn id(&self) {
        if self.json {
            println!(
                "{{\"schema\":\"cpl-id/1\",\"build\":\"{}\"}}",
                env!("CPL_BUILD_ID")
            );
        }
    }

    fn record(&mut self, item: &str, stage: &str, what: &str, lines: &[String]) {
        if self.printed == self.limit {
            self.dropped += 1;
            return;
        }
        self.printed += 1;
        if !self.json {
            println!("== {item} @ {stage} ({what})");
            return lines.iter().for_each(|l| println!("{l}"));
        }
        let body = match what {
            "gone" => "\"gone\":true".to_string(),
            _ => format!(
                "{}:[{}]",
                quote(what),
                lines.iter().map(|l| quote(l)).collect::<Vec<_>>().join(",")
            ),
        };
        println!(
            "{{\"schema\":\"cpl-dump/1\",\"item\":{},\"stage\":\"{stage}\",{body}}}",
            quote(item)
        );
    }

    fn end(&self, matched: usize, glob: &str, by_stage: &[(&str, Vec<cpl_next::facade::Dumped>)]) {
        let next = if matched == 0 {
            let mut all: Vec<&str> = (by_stage.iter())
                .flat_map(|(_, fs)| fs.iter().map(|f| f.item.as_str()))
                .collect();
            all.sort();
            all.dedup();
            let some: Vec<&str> = all.into_iter().take(20).collect();
            format!(
                "no fn matches --item {glob}; some that exist: {}",
                some.join(", ")
            )
        } else if self.dropped > 0 {
            "narrow with --item GLOB or --stage S, or raise --limit".to_string()
        } else {
            String::new()
        };
        match self.json {
            true => println!(
                "{{\"schema\":\"cpl-end/1\",\"records\":{},\"dropped\":{},\"limit\":{},\"items\":{matched},\"next\":{}}}",
                self.printed, self.dropped, self.limit, quote(&next)
            ),
            false => println!("[end] {} records, {} dropped (limit {}), {matched} items {next}", self.printed, self.dropped, self.limit),
        }
    }
}

/// The lines `b` loses (`-N: text`, `N` its line in `b`) and `n` gains (`+N: text`), from their
/// longest common subsequence.
fn changed(b: &str, n: &str) -> Vec<String> {
    let (b, n): (Vec<&str>, Vec<&str>) = (b.lines().collect(), n.lines().collect());
    let mut lcs = vec![vec![0u32; n.len() + 1]; b.len() + 1];
    for i in (0..b.len()).rev() {
        for j in (0..n.len()).rev() {
            lcs[i][j] = if b[i] == n[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < b.len() || j < n.len() {
        if i < b.len() && j < n.len() && b[i] == n[j] {
            (i, j) = (i + 1, j + 1);
        } else if j < n.len() && (i == b.len() || lcs[i][j + 1] >= lcs[i + 1][j]) {
            out.push(format!("+{}: {}", j + 1, n[j]));
            j += 1;
        } else {
            out.push(format!("-{}: {}", i + 1, b[i]));
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::changed;

    #[test]
    fn a_diff_names_each_lost_and_gained_line() {
        assert_eq!(
            changed("a\nb\nc", "a\nx\nc\nd"),
            ["+2: x", "-2: b", "+4: d"]
        );
        assert!(changed("a\nb", "a\nb").is_empty());
    }
}
