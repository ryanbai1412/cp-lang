//! `cpl doc --format json [std | FILE...]` (cli.md 10.1): the documented items of std or of the
//! files, as the site's reference and the editor's language data read them.
use crate::report::unread;
use crate::{Args, Exit, Report};
use cpl_api::{render_diagnostics, Depth, DocItem, DocLink, DocModule, Example, FileId, Snapshot};
use cpl_json::{obj, Value};

pub(crate) fn report(args: &Args, snapshot: &Snapshot) -> Report {
    let mut stderr = String::new();
    let mut exit = Exit::Ok;
    let modules = match args.std {
        true => crate::now(snapshot.std_docs()).unwrap_or_else(|why| {
            stderr.push_str(&format!("cpl: std could not be read: {why}\n"));
            exit = Exit::Internal;
            Vec::new()
        }),
        false => {
            let mut read = Vec::new();
            for (path, got) in &args.files {
                let id = FileId::new(path);
                match (got, snapshot.file(&id)) {
                    (Ok(()), Some(file)) => {
                        let diags = crate::now(file.diagnostics(Depth::Syntax));
                        stderr.push_str(&render_diagnostics(&diags, path, file.text()));
                        read.push(id);
                    }
                    (Err(why), _) => {
                        stderr.push_str(&unread(path, why));
                        exit = Exit::Errors;
                    }
                    (Ok(()), None) => unreachable!("`read` applies every file it reads"),
                }
            }
            snapshot.docs(&read)
        }
    };
    let json = obj([(
        "modules",
        modules.iter().map(module).collect::<Vec<_>>().into(),
    )]);
    let mut r = Report::new(json, exit);
    r.stderr = stderr.into_bytes();
    r
}

fn module(m: &DocModule) -> Value {
    obj([
        ("name", m.name.as_str().into()),
        ("path", m.path.as_str().into()),
        ("doc", m.doc.as_str().into()),
        ("prose", m.prose.as_str().into()),
        ("start", strings(&m.start)),
        ("items", m.items.iter().map(item).collect::<Vec<_>>().into()),
        ("examples", examples(&m.examples)),
        ("links", links(&m.links)),
    ])
}

fn item(i: &DocItem) -> Value {
    let fact = |f: &Option<String>| f.as_deref().map_or(Value::Null, Into::into);
    obj([
        ("kind", i.kind.into()),
        ("name", i.name.as_str().into()),
        ("signature", i.signature.as_str().into()),
        ("getter", i.getter.into()),
        (
            "bounds",
            i.bounds
                .iter()
                .map(|(subject, traits)| {
                    obj([
                        ("subject", subject.as_str().into()),
                        ("traits", strings(traits)),
                    ])
                })
                .collect::<Vec<_>>()
                .into(),
        ),
        ("gives", fact(&i.gives)),
        (
            "arguments",
            i.arguments
                .iter()
                .map(|a| {
                    obj([
                        ("name", a.name.as_str().into()),
                        ("label", fact(&a.label)),
                        ("mode", a.mode.into()),
                        ("variadic", a.variadic.into()),
                        ("type", fact(&a.ty)),
                        ("default", fact(&a.default)),
                    ])
                })
                .collect::<Vec<_>>()
                .into(),
        ),
        ("doc", i.doc.as_str().into()),
        ("summary", i.summary.as_str().into()),
        ("indexed", i.indexed().into()),
        ("prose", i.prose.as_str().into()),
        (
            "facts",
            obj([
                ("cost", fact(&i.facts.cost)),
                ("traps", fact(&i.facts.traps)),
                ("empty", fact(&i.facts.empty)),
                ("ties", fact(&i.facts.ties)),
                ("order", fact(&i.facts.order)),
            ]),
        ),
        ("short", fact(&i.short)),
        (
            "params",
            (i.params.iter())
                .map(|(name, text)| {
                    obj([
                        ("name", name.as_str().into()),
                        ("text", text.as_str().into()),
                    ])
                })
                .collect::<Vec<_>>()
                .into(),
        ),
        (
            "see",
            (i.see.iter())
                .map(|s| obj([("name", s.name.as_str().into()), ("why", fact(&s.why))]))
                .collect::<Vec<_>>()
                .into(),
        ),
        // What a hover card shows of the item (`Card` of crates/cpl-api/schema.json).
        (
            "card",
            cpl_api::Wire::to_json(&cpl_api::card(&i.signature, Some(&i.doc))),
        ),
        ("line", i.line.into()),
        (
            "definition",
            i.definition.map_or(Value::Null, |(line, character)| {
                obj([("line", line.into()), ("character", character.into())])
            }),
        ),
        ("examples", examples(&i.examples)),
        (
            "members",
            i.members.iter().map(item).collect::<Vec<_>>().into(),
        ),
        ("aliases", strings(&i.aliases)),
        ("links", links(&i.links)),
        ("public", i.public.into()),
        ("prelude", i.prelude.into()),
        ("free_form", i.free_form.into()),
    ])
}

fn examples(es: &[Example]) -> Value {
    let text = |t: &Option<String>| t.as_deref().map_or(Value::Null, Into::into);
    (es.iter())
        .map(|e| {
            let (setup, expr, value) = e.claim();
            obj([
                ("setup", strings(&setup)),
                ("expr", expr.into()),
                ("value", text(&value)),
                ("code", text(&e.code)),
                ("text", e.text.as_str().into()),
                ("line", e.line.into()),
                ("block", e.block.into()),
                ("stdin", text(&e.stdin)),
                ("expect", text(&e.expect)),
            ])
        })
        .collect::<Vec<_>>()
        .into()
}

fn links(ls: &[DocLink]) -> Value {
    (ls.iter())
        .map(|l| {
            obj([
                ("text", l.text.as_str().into()),
                ("path", l.path.as_str().into()),
                ("module", l.module.as_str().into()),
                ("anchor", l.anchor.as_str().into()),
            ])
        })
        .collect::<Vec<_>>()
        .into()
}

fn strings(ss: &[String]) -> Value {
    ss.iter()
        .map(|s| s.as_str().into())
        .collect::<Vec<Value>>()
        .into()
}
