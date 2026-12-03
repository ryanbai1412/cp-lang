//! `cpl-dev query FILE NAME[@GLOB] [--deps] [--limit N] [--text]`: the answers query NAME holds
//! once FILE is built, one `cpl-query/1` record per key whose item (or, for a key with none, whose
//! text) matches GLOB, by key text (signals.md 4.4). `--deps` adds `read`: each query or input
//! the answer read, in order, at most `READS` of them. Keys and values print by parts (`Show`,
//! which every query's key and value must implement): a key's item is its path, its other parts
//! fields; a text field is cut at `CUT` characters.
use crate::log::{exit, glob, quote, val};
use crate::out::{limit, Out};
use cpl_api::dev::{Build, Row};
use cpl_base::log::Val;
use cpl_base::show::Shown;

const LIMIT: usize = 200;
const CUT: usize = 4000;
const READS: usize = 100;

pub fn main(args: &[String]) {
    let usage = || -> ! {
        eprintln!("usage: cpl-dev query FILE NAME[@GLOB] [--deps] [--limit N] [--text]");
        exit(2)
    };
    let pos: Vec<&String> = (args.iter().enumerate())
        .filter(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--limit"))
        .map(|(_, a)| a)
        .collect();
    let (&[path, spec], Some(limit)) = (&pos[..], limit(args, LIMIT)) else {
        usage()
    };
    let (name, keys) = spec.split_once('@').unwrap_or((spec, "*"));
    let deps = args.iter().any(|a| a == "--deps");
    let (snapshot, file, _) = crate::cmd::disk_build(args, path);
    let rows = crate::cli::now(snapshot.query(&file, &Build::default(), name));
    let mut out = Out::new(args, limit);
    let rows = match rows {
        Ok(rows) => rows,
        Err(names) => {
            let next = format!(
                "no query `{name}` holds answers; these do: {}",
                names.join(", ")
            );
            out.end(&[("keys", "0".into())], &next);
            exit(2)
        }
    };
    let matched: Vec<&Row> = (rows.iter())
        .filter(|r| glob(keys, r.key.item.as_deref().unwrap_or(&r.key.text())))
        .collect();
    for r in &matched {
        if !out.room() {
            continue;
        }
        match out.json {
            true => println!(
                "{{\"schema\":\"cpl-query/1\",\"query\":{},\"key\":{},\"value\":{}{}}}",
                quote(name),
                json(&r.key),
                json(&r.value),
                if deps { reads(r) } else { String::new() }
            ),
            false => {
                println!("{name}({}) = {}", r.key.text(), cut(&r.value).text());
                for (q, k) in r.read.iter().take(if deps { READS } else { 0 }) {
                    println!("  reads {q}({})", k.text());
                }
                if deps && r.read.len() > READS {
                    println!("  [+{} more reads]", r.read.len() - READS);
                }
            }
        }
    }
    let next = match (matched.len(), out.dropped()) {
        (0, _) => {
            let some: Vec<String> = rows.iter().take(20).map(|r| r.key.text()).collect();
            format!(
                "no key of `{name}` matches `{keys}`; {} of {} that do exist: {}",
                some.len(),
                rows.len(),
                some.join(" | ")
            )
        }
        (_, 0) => String::new(),
        _ => format!("narrow with {name}@GLOB, or raise --limit"),
    };
    let extra = [
        ("keys", matched.len().to_string()),
        ("held", rows.len().to_string()),
    ];
    out.end(&extra, &next);
}

/// `,"read":[{"query":Q,"key":K},..]`, and `"read_dropped":N` past `READS`.
fn reads(r: &Row) -> String {
    let each: Vec<String> = (r.read.iter().take(READS))
        .map(|(q, k)| format!("{{\"query\":{},\"key\":{}}}", quote(q), json(k)))
        .collect();
    let dropped = r.read.len().saturating_sub(READS);
    format!(",\"read\":[{}],\"read_dropped\":{dropped}", each.join(","))
}

/// A shown key or value as a JSON object: `item`, then its fields, long text cut.
fn json(s: &Shown) -> String {
    let s = cut(s);
    let item = s.item.as_deref().map_or("null".to_string(), quote);
    let fields: Vec<String> = (s.fields.iter())
        .map(|(k, v)| format!(",{}:{}", quote(k), val(v)))
        .collect();
    format!("{{\"item\":{item}{}}}", fields.concat())
}

fn cut(s: &Shown) -> Shown {
    let cut = |v: &Val<'static>| match v {
        Val::Text(t) if t.chars().count() > CUT => {
            let kept: String = t.chars().take(CUT).collect();
            Val::Text(format!("{kept}… ({} more chars)", t.chars().count() - CUT))
        }
        v => v.clone(),
    };
    Shown {
        item: s.item.clone(),
        fields: s.fields.iter().map(|(k, v)| (*k, cut(v))).collect(),
    }
}
