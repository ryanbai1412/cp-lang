//! The wire (core.md §9): every answer reads back as itself and fits the schema, the
//! checked-in schema is the generated one, and each change of it is additive.
use super::*;
use crate::{Cancel, Workspace};
use std::fmt::Debug;
use std::path::Path;
use std::process::Command;

const SCHEMA_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/schema.json");

/// Why `v` is no value of `schema`, which may point into `defs`; every keyword the generator
/// writes is checked, and any other is refused so the check can't silently pass one by.
fn fits(v: &Value, schema: &Value, defs: &Value, at: &str) -> Result<(), String> {
    let s = schema
        .as_object()
        .ok_or(format!("{at}: schema {schema} is no object"))?;
    let fail = |why: &str| Err(format!("{at}: {why}: {v}"));
    for (key, want) in s {
        match key.as_str() {
            "$ref" => {
                let name = want.as_str().unwrap().strip_prefix("#/$defs/").unwrap();
                let def = defs.get(name).ok_or(format!("{at}: no def `{name}`"))?;
                fits(v, def, defs, at)?;
            }
            "anyOf" | "oneOf" => {
                let n = (want.as_array().unwrap().iter())
                    .filter(|s| fits(v, s, defs, at).is_ok())
                    .count();
                if n == 0 || (key == "oneOf" && n > 1) {
                    return fail(&format!("{n} branches of its `{key}` take it"));
                }
            }
            "const" if v != want => return fail(&format!("not {want}")),
            "enum" if !want.as_array().unwrap().contains(v) => return fail("not in its enum"),
            "type" => {
                let ok = match want.as_str().unwrap() {
                    "object" => v.as_object().is_some(),
                    "array" => v.as_array().is_some(),
                    "string" => v.as_str().is_some(),
                    "integer" => matches!(v, Value::Int(_)),
                    "boolean" => v.as_bool().is_some(),
                    "null" => v.is_null(),
                    t => return Err(format!("{at}: no type `{t}`")),
                };
                if !ok {
                    return fail(&format!("not of type {want}"));
                }
            }
            "properties" => {
                for (name, p) in want.as_object().unwrap() {
                    if let Some(m) = v.get(name) {
                        fits(m, p, defs, &format!("{at}.{name}"))?;
                    }
                }
            }
            "required" => {
                for name in want.as_array().unwrap() {
                    if v.get(name.as_str().unwrap()).is_none() {
                        return fail(&format!("lacks {name}"));
                    }
                }
            }
            "items" => {
                for (i, item) in v.as_array().into_iter().flatten().enumerate() {
                    fits(item, want, defs, &format!("{at}[{i}]"))?;
                }
            }
            "prefixItems" => {
                let items = v.as_array().unwrap_or_default();
                for (i, (item, s)) in items.iter().zip(want.as_array().unwrap()).enumerate() {
                    fits(item, s, defs, &format!("{at}[{i}]"))?;
                }
            }
            "minItems" | "maxItems" => {
                let n = v.as_array().map_or(0, <[Value]>::len) as i64;
                let bound = want.as_i64().unwrap();
                if (key == "minItems" && n < bound) || (key == "maxItems" && n > bound) {
                    return fail(&format!("{n} items, past its {key}"));
                }
            }
            "minimum" | "maximum" => {
                let (n, bound) = (v.as_i64().unwrap_or_default(), want.as_i64().unwrap());
                if (key == "minimum" && n < bound) || (key == "maximum" && n > bound) {
                    return fail(&format!("past its {key} {bound}"));
                }
            }
            "const" | "enum" => {}
            k => return Err(format!("{at}: the check knows no keyword `{k}`")),
        }
    }
    Ok(())
}

/// `x` on the wire fits its schema, survives JSON text, and reads back as `x`.
fn round<T: Wire + PartialEq + Debug>(x: &T, all: &Value) -> Value {
    let v = x.to_json();
    let schema = T::schema(&mut Defs::new());
    let defs = all.get("$defs").unwrap();
    if let Err(e) = fits(&v, &schema, defs, "$") {
        panic!("{x:?} does not fit its schema: {e}");
    }
    let text = cpl_json::to_string(&v);
    assert_eq!(cpl_json::parse(&text).unwrap(), v, "{text}");
    assert_eq!(T::from_json(&v).as_ref(), Ok(x), "{text}");
    v
}

/// Solutions whose answers reach overloads, domains, structs, methods and generics.
const SOLUTIONS: [&str; 3] = ["egoi22p7", "noi20p1", "aac4p2"];

fn ident_starts(text: &str) -> Vec<u32> {
    let b = text.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    (0..b.len())
        .filter(|&i| b[i].is_ascii_alphabetic() && (i == 0 || !word(b[i - 1])))
        .map(|i| i as u32)
        .collect()
}

#[test]
fn slow_every_answer_on_the_corpus_reads_back_and_fits_the_schema() {
    let all = schema();
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/problems");
    for name in SOLUTIONS {
        let text = std::fs::read_to_string(corpus.join(name).join("port.cp")).unwrap();
        let file = FileId::new("port.cp");
        let mut ws = Workspace::closed_warm();
        let change = Change::SetText {
            file: file.clone(),
            text: text.as_str().into(),
        };
        let v = change.to_json();
        let back = format!("{:?}", Change::from_json(&v).unwrap());
        assert_eq!(back, format!("{change:?}"));
        ws.apply(vec![change]);
        let snapshot = ws.snapshot();
        let api = snapshot.file(&file).unwrap();
        round(&api.outline().unwrap().to_vec(), &all);
        round(&api.folds().unwrap().to_vec(), &all);
        round(&api.highlights().unwrap(), &all);
        let mut decls = Vec::new();
        for at in ident_starts(&text) {
            let hover = api.hover(at).unwrap();
            round(&hover, &all);
            decls.extend(hover.and_then(|h| h.decl));
        }
        decls.sort_by(|a, b| a.key.cmp(&b.key));
        decls.dedup_by(|a, b| a.key == b.key);
        for decl in &decls {
            round(&api.uses(decl).unwrap(), &all);
            match api.rename(decl, "renamed").unwrap() {
                Ok(edits) => round(&edits, &all),
                Err(e) => round(&e, &all),
            };
        }
        for (i, c) in text.bytes().enumerate() {
            let after = i as u32 + 1;
            if matches!(c, b'(' | b',') {
                round(&api.signature_at(after).unwrap(), &all);
            }
            if c == b'.' {
                round(&api.complete(after).unwrap(), &all);
            }
        }
        for at in ident_starts(&text).into_iter().step_by(25) {
            round(&api.complete(at + 1).unwrap(), &all);
        }
        assert!(decls.len() >= 10, "{name}: {} declarations", decls.len());
    }
}

#[test]
fn every_end_of_a_run_reads_back_and_fits_the_schema() {
    let all = schema();
    let run = |src: &str, stdin: &str, limits: Limits, cancel: bool| {
        let file = FileId::new("run.cp");
        let mut ws = Workspace::closed_warm();
        ws.apply(vec![Change::SetText {
            file: file.clone(),
            text: src.into(),
        }]);
        let input = RunInput {
            stdin: stdin.as_bytes().to_vec(),
            limits,
        };
        let v = round(&input.limits, &all);
        assert_eq!(v.get("steps").and_then(Value::as_u64), Some(limits.steps));
        let back = RunInput::from_json(&input.to_json()).unwrap();
        assert_eq!(
            (back.stdin, back.limits),
            (input.stdin.clone(), input.limits)
        );
        let program = ws.snapshot().program(&file).unwrap().unwrap();
        let stop = Cancel::default();
        if cancel {
            stop.cancel();
        }
        let ran = program.run(input, &stop);
        round(&ran, &all);
        ran.end
    };
    let plenty = Limits::default();
    assert_eq!(
        run("print(read() + 1)\n", "41\n", plenty, false),
        RunEnd::Exit(0)
    );
    let trap = run("print(10 / read())\n", "0\n", plenty, false);
    assert!(matches!(trap, RunEnd::Trap { .. }), "{trap:?}");
    let spin = "var i = 0\nwhile true:\n    i += 1\n";
    let few = Limits {
        steps: 10,
        ..plenty
    };
    let limit = run(spin, "", few, false);
    assert_eq!(limit, RunEnd::Limit(LimitKind::Steps));
    assert_eq!(run(spin, "", plenty, true), RunEnd::Cancelled);
    let bytes = RunResult {
        stdout: vec![0, 0xff, b'\n'],
        stderr: Vec::new(),
        end: RunEnd::Exit(-1),
        steps: u64::from(u32::MAX) + 1,
        truncated: true,
    };
    round(&bytes, &all);
}

#[test]
fn every_variant_of_an_error_or_a_key_reads_back_and_fits_the_schema() {
    let all = schema();
    let path = ItemPath::new("program", "f", Some(2));
    let at = (FileId::new("a b.cp"), Span::new(3, 7));
    for e in [
        RenameError::NotInWorkspace,
        RenameError::InvalidName,
        RenameError::Conflict { at: at.clone() },
        RenameError::Stale,
        RenameError::Unchanged,
        RenameError::Internal("é\n\"".into()),
    ] {
        round(&e, &all);
    }
    let name = || "x".to_string();
    let item = || path.clone();
    let keys = [
        DeclKey::Item(item()),
        DeclKey::TopValue {
            item: item(),
            name: name(),
        },
        DeclKey::Local {
            item: item(),
            name: name(),
            binder: 4,
        },
        DeclKey::Param {
            fn_: item(),
            name: name(),
        },
        DeclKey::Field {
            owner: item(),
            name: name(),
        },
        DeclKey::Variant {
            owner: item(),
            name: name(),
        },
        DeclKey::Generic {
            item: item(),
            name: name(),
        },
        DeclKey::CtxField {
            ctx: item(),
            name: name(),
        },
        DeclKey::Label {
            item: item(),
            name: name(),
            binder: 5,
        },
        DeclKey::Domain {
            item: item(),
            name: name(),
            binder: 6,
        },
        DeclKey::Module("std.marks".into()),
        DeclKey::Root("std".into()),
        DeclKey::Decorator("memo".into()),
        DeclKey::Owned {
            owner: Box::new(DeclKey::Item(item())),
            path: "Pre".into(),
        },
    ];
    for key in keys {
        round(
            &DeclRef {
                key,
                revision: 9,
                at: Some(at.clone()),
                std: false,
            },
            &all,
        );
    }
    for depth in [Depth::Syntax, Depth::Full] {
        round(&depth, &all);
    }
    let remove = Change::Remove { file: at.0.clone() };
    let back = Change::from_json(&remove.to_json()).unwrap();
    assert_eq!(format!("{back:?}"), format!("{remove:?}"));
}

#[test]
fn a_value_of_the_wrong_shape_says_where_and_an_unknown_member_is_ignored() {
    let read = |text: &str| Hover::from_json(&cpl_json::parse(text).unwrap());
    let ok = r#"{"range":{"start":1,"end":2},"title":"t","notes":[],"later":true}"#;
    let hover = read(ok).unwrap();
    assert_eq!((hover.ty, hover.decl), (None, None));
    let err = |text: &str| read(text).unwrap_err().to_string();
    assert_eq!(err(r#"{"title":"t","notes":[]}"#), "at range: missing");
    assert_eq!(
        err(r#"{"range":{"start":1,"end":-2},"title":"t","notes":[]}"#),
        "at range.end: -2 is out of range for u32"
    );
    assert_eq!(
        err(r#"{"range":{"start":1,"end":2},"title":"t","notes":["a",3]}"#),
        "at notes.1: expected a string, found an integer"
    );
    let decl = r#"{"range":{"start":1,"end":2},"title":"t","notes":[],
        "decl":{"key":{"kind":"Nope"},"revision":1,"std":true}}"#;
    assert_eq!(err(decl), "at decl.key.kind: no `Nope` in DeclKey");
    let trap = r#"{"kind":"Trap","code":"Z9","message":""}"#;
    let e = RunEnd::from_json(&cpl_json::parse(trap).unwrap()).unwrap_err();
    assert_eq!(e.to_string(), "at code: `Z9` is no diagnostic code");
}

/// Check api.schema-current: `CPL_BLESS=1` writes the generated schema.
#[test]
fn the_checked_in_schema_is_the_one_the_types_generate() {
    let made = schema_text();
    if std::env::var_os("CPL_BLESS").is_some() {
        std::fs::write(SCHEMA_FILE, &made).unwrap();
    }
    let kept = std::fs::read_to_string(SCHEMA_FILE).unwrap_or_default();
    assert!(
        kept == made,
        "crates/cpl-api/schema.json is stale; `CPL_BLESS=1 cargo nextest run -p cpl-api \
         the_checked_in_schema` writes it, and check api.schema-compatible then holds the change \
         to adding optional fields unless SCHEMA's major rises"
    );
}

/// Check api.schema-compatible: each commit's schema over the one before it, and the working
/// tree's over HEAD's, so no break hides behind a later commit of the same push.
#[test]
fn each_change_of_the_checked_in_schema_only_adds_optional_fields() {
    let dir = env!("CARGO_MANIFEST_DIR");
    let git = |args: &[&str]| {
        let out = Command::new("git").arg("-C").arg(dir).args(args).output();
        let out = out.expect("check api.schema-compatible reads the schema's git history");
        out.status
            .success()
            .then(|| String::from_utf8(out.stdout).unwrap())
    };
    let log = git(&["log", "--format=%H", "--reverse", "--", "schema.json"]).unwrap();
    let mut kept: Vec<(String, Option<String>)> = (log.lines())
        .map(|c| {
            (
                c[..9].to_string(),
                git(&["show", &format!("{c}:./schema.json")]),
            )
        })
        .collect();
    let now = std::fs::read_to_string(SCHEMA_FILE).ok();
    kept.push(("the working tree".into(), now));
    for pair in kept.windows(2) {
        let [(_, Some(was)), (at, now)] = pair else {
            continue;
        };
        let now = now
            .as_deref()
            .unwrap_or_else(|| panic!("{at} deletes schema.json"));
        let parse = |t: &str| cpl_json::parse(t).expect("schema.json is JSON");
        let broken = breaks(&parse(was), &parse(now));
        assert!(broken.is_empty(), "{at} breaks the schema: {broken:#?}");
    }
}

/// What [`breaks`] allows and refuses, on the real schema edited.
#[test]
fn a_schema_change_within_a_major_only_adds_optional_fields() {
    let old = schema();
    let edit = |minor: i64, major: i64, f: &dyn Fn(&mut BTreeMap<String, Value>)| {
        let mut new = old.clone();
        let o = new.as_object_mut().unwrap();
        o.insert(
            "version".into(),
            Value::Array(vec![major.into(), minor.into()]),
        );
        f(o.get_mut("$defs").unwrap().as_object_mut().unwrap());
        breaks(&old, &new)
    };
    fn hover(d: &mut BTreeMap<String, Value>) -> &mut BTreeMap<String, Value> {
        d.get_mut("Hover").unwrap().as_object_mut().unwrap()
    }
    fn props(d: &mut BTreeMap<String, Value>) -> &mut BTreeMap<String, Value> {
        hover(d)
            .get_mut("properties")
            .unwrap()
            .as_object_mut()
            .unwrap()
    }
    let int = || cpl_json::obj([("type", "integer".into())]);
    let (major, minor) = (i64::from(SCHEMA.0), i64::from(SCHEMA.1));
    let same = |_: &mut BTreeMap<String, Value>| {};
    assert_eq!(edit(minor, major, &same), Vec::<String>::new());
    let add = |d: &mut BTreeMap<String, Value>| {
        props(d).insert("cost".into(), int());
    };
    assert_eq!(edit(minor + 1, major, &add), Vec::<String>::new());
    assert_eq!(
        edit(minor, major, &add).len(),
        1,
        "a change keeps its minor version"
    );
    let require = |d: &mut BTreeMap<String, Value>| {
        add(d);
        let required = hover(d).get_mut("required").unwrap();
        let Value::Array(r) = required else {
            unreachable!()
        };
        r.push("cost".into());
    };
    assert_eq!(
        edit(minor + 1, major, &require),
        vec!["Hover: `required` changes"]
    );
    let remove = |d: &mut BTreeMap<String, Value>| {
        props(d).remove("docs");
    };
    assert_eq!(
        edit(minor + 1, major, &remove),
        vec!["Hover.docs is removed"]
    );
    assert_eq!(edit(0, major + 1, &remove), Vec::<String>::new());
    let retype = |d: &mut BTreeMap<String, Value>| {
        props(d).insert("title".into(), int());
    };
    assert_eq!(
        edit(minor + 1, major, &retype),
        vec!["Hover.title: `type` changes"]
    );
    let variant = |d: &mut BTreeMap<String, Value>| {
        let kind = d.get_mut("UseKind").unwrap().as_object_mut().unwrap();
        let Some(Value::Array(e)) = kind.get_mut("enum") else {
            unreachable!()
        };
        e.push("Call".into());
    };
    assert_eq!(
        edit(minor + 1, major, &variant),
        vec!["UseKind: `enum` changes"]
    );
    let drop_type = |d: &mut BTreeMap<String, Value>| {
        d.remove("Fold");
    };
    assert_eq!(
        edit(minor + 1, major, &drop_type),
        vec!["`Fold` is removed"]
    );
    let new_type = |d: &mut BTreeMap<String, Value>| {
        d.insert("Cost".into(), int());
    };
    assert_eq!(edit(minor + 1, major, &new_type), Vec::<String>::new());
    if minor > 0 {
        assert_eq!(edit(minor - 1, major, &same).len(), 1);
    }
    if major > 0 {
        assert_eq!(edit(minor, major - 1, &same).len(), 1);
    }
}
