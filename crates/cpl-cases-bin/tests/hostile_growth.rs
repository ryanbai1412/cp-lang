//! Hostile text costs the editor time linear in its size (check perf.hostile-growth,
//! recovery.md R6): for each hostile shape at n = 1k, 2k and 4k, every request's time at 2n is
//! at most 2.5 times its time at n, and at 4k under [`CEILING`]. Each time is the least of
//! [`REPEATS`] runs, each the first ask after an edit, so nothing is answered from memo and a
//! busy machine only adds time. The requests run on the analysis stack, as the editor's do.

use cpl_api::{Change, Depth, FileApi, FileId, Workspace};
use std::hint::black_box;
use std::time::{Duration, Instant};

// The allocator cpl-driver ships with: the in-process checks run on it as the binaries do.
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

const SIZES: [usize; 3] = [1000, 2000, 4000];
/// The most a request's time may grow when the text doubles.
const GROWTH: f64 = 2.5;
/// The most any request may take at the largest size, in the debug build the nightly runs:
/// the slowest takes about 1 s there.
const CEILING: Duration = Duration::from_secs(4);
const REPEATS: usize = 5;

type Shape = (&'static str, fn(usize) -> String);

/// The oracle's shapes, `n` brackets, operators, lines or characters big.
const SHAPES: [Shape; 5] = [
    ("closed brackets", |n| {
        format!("let x = {}1{}\nprint(x)\n", "(".repeat(n), ")".repeat(n))
    }),
    ("unclosed brackets", |n| {
        format!("let x = {}1\nprint(x)\n", "([".repeat(n / 2))
    }),
    ("operator chain", |n| {
        format!("let x = {}1\nprint(x)\n", "1 + ".repeat(n))
    }),
    ("unclosed lines", |n| {
        (0..n).map(|i| format!("let x{i} = (1 +\n")).collect()
    }),
    ("unclosed string", |n| {
        format!("let s = \"{}\nprint(s)\n", "x".repeat(n))
    }),
];

type Request = (&'static str, fn(&FileApi, u32));

/// What the editor asks of an open file, at `at` where it takes a place.
const REQUESTS: [Request; 8] = [
    ("diagnostics", |f, _| {
        let _ = black_box(f.diagnostics(Depth::Full));
    }),
    ("outline", |f, _| {
        let _ = black_box(f.outline());
    }),
    ("folds", |f, _| {
        let _ = black_box(f.folds());
    }),
    ("highlights", |f, _| {
        let _ = black_box(f.highlights());
    }),
    ("hover", |f, at| {
        let _ = black_box(f.hover(at));
    }),
    ("signature", |f, at| {
        let _ = black_box(f.signature_at(at));
    }),
    ("complete", |f, at| {
        let _ = black_box(f.complete(at));
    }),
    ("format", |f, _| {
        let _ = black_box(f.format_edits());
    }),
];

#[test]
fn every_request_grows_linearly_on_hostile_text() {
    let analysis = std::thread::Builder::new().stack_size(cpl_api::ANALYSIS_STACK);
    let failures = (analysis.spawn(failures).unwrap().join()).unwrap();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Each shape and request whose growth or time breaks the oracle, with its times.
fn failures() -> Vec<String> {
    let mut ws = Workspace::closed();
    let file = FileId::new("hostile.cp");
    let mut edits = 0;
    let mut out = Vec::new();
    for (shape, text) in SHAPES {
        let texts = SIZES.map(text);
        for (request, ask) in REQUESTS {
            let times = texts.each_ref().map(|text| {
                let at = (text.len() / 2) as u32;
                (0..REPEATS)
                    .map(|_| {
                        edits += 1;
                        let text = format!("{text}# edit {edits}\n");
                        ws.apply(vec![Change::SetText {
                            file: file.clone(),
                            text: text.into(),
                        }]);
                        let snapshot = ws.snapshot();
                        let f = snapshot.file(&file).unwrap();
                        let t = Instant::now();
                        ask(&f, at);
                        t.elapsed()
                    })
                    .min()
                    .unwrap()
            });
            let grows = times
                .windows(2)
                .any(|w| w[1].as_secs_f64() > GROWTH * w[0].as_secs_f64());
            if grows || times[SIZES.len() - 1] > CEILING {
                out.push(format!(
                    "{shape}: {request} took {times:?} at n = {SIZES:?}"
                ));
            }
        }
    }
    out
}
