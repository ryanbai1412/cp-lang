//! Exact counterparts to the body and lowering counts. Each build here is
//! checked, so a key is its scope, the function and whether it sees the top level.
use super::*;
use cpl_base::log::{Event, Level, Sink, Topic, Val};
use std::sync::Mutex;

#[derive(Default)]
struct Keys(Mutex<Vec<String>>);

impl Sink for Keys {
    fn on(&self, topic: Topic, _: Level, _: Option<&str>) -> bool {
        topic == Topic::Query
    }

    fn emit(&self, event: &Event<'_>) {
        if !matches!(event.what, "body" | "lowered")
            || event.fields.iter().any(|(key, _)| *key == "hit")
        {
            return;
        }
        let item = event.item.expect("each body query names a function");
        let mut key = format!("{} {item}", event.what);
        for (field, value) in event.fields {
            match (*field, value) {
                ("file", Val::Text(file)) if file == PROGRAM => {}
                ("flag", Val::Bool(false)) | ("stage", _) => {}
                ("flag", Val::Bool(true)) => key.push_str(" with top"),
                _ => key.push_str(&format!(" {field}={value}")),
            }
        }
        self.0.lock().unwrap().push(key);
    }
}

#[test]
fn declaration_edits_recheck_exact_keys() {
    let check = |base: &str, edit: &str, expected: &[&str]| {
        let keys = Arc::new(Keys::default());
        let counts = reran_with(base, edit, Some(keys.clone()));
        let mut actual = keys.0.lock().unwrap();
        let n = |q: &str| counts.get(q).copied().unwrap_or(0);
        assert_eq!(actual.len(), n("body") + n("lowered"));
        actual.sort();
        assert_eq!(actual.as_slice(), expected, "after editing to {edit}");
    };

    check(
        BASE,
        &changed_signature(),
        &["body program.h", "lowered program.h"],
    );
    check(
        TRAITS,
        &added_impl(),
        &[
            "body program.impl Tag for Q",
            "lowered program.impl Tag for Q",
        ],
    );
    check(&added_impl(), TRAITS, &[]);
    check(BASE, &added_fn(), &["body program.k", "lowered program.k"]);
    check(MEMO, &added_struct(), &[]);
    check(
        DOMS,
        &added_domain(),
        &[
            "body program.halves",
            "body program.halves with top",
            "body program.thirds",
            "body program.thirds with top",
            "lowered program.thirds",
            "lowered program.thirds with top",
        ],
    );
}
