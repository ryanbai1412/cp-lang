//! Workspace revisions, snapshots and diagnostics by depth (core.md §3).
use super::{Change, Depth, Workspace};
use cpl_diag::{FileId, Span};

// The local gate runs these tests together. In nextest each process
// answers only one test, so keep exercising a cold workspace there.
fn workspace() -> Workspace {
    if std::env::var_os("NEXTEST").is_some() {
        Workspace::closed()
    } else {
        Workspace::closed_warm()
    }
}

fn set(ws: &mut Workspace, text: &str) -> FileId {
    let file = FileId::new("program.cp");
    let text = text.into();
    ws.apply(vec![Change::SetText {
        file: file.clone(),
        text,
    }]);
    file
}

#[test]
fn a_clean_program_has_no_diagnostics() {
    let mut ws = Workspace::closed();
    let f = set(&mut ws, "let x = 1\nprint(x + 2)\n");
    let s = ws.snapshot();
    assert_eq!(
        s.file(&f).unwrap().diagnostics(Depth::Full).unwrap(),
        vec![]
    );
}

#[test]
fn a_recording_keeps_the_built_revision_and_distinguishes_shadowed_locals() {
    let mut ws = workspace();
    let src = "fn f(n: Int) -> Int:\n    var x = n\n    if n > 0:\n        let x = n + 1\n        print(x)\n    x = x + 1\n    return x\nprint(f(2))\n";
    let file = set(&mut ws, src);
    let run = ws
        .snapshot()
        .prepare_run(&file, Default::default(), true)
        .unwrap()
        .unwrap();
    set(&mut ws, "print(9)\n");
    let (result, recording) = run.run(&Default::default());
    assert_eq!(result.stdout, b"3\n3\n");
    let xs: Vec<_> = recording
        .unwrap()
        .events
        .into_iter()
        .filter(|e| e.name == "x")
        .collect();
    assert_eq!(xs.len(), 3, "{xs:?}");
    assert!(xs[0].binding.is_some());
    assert_ne!(xs[0].binding, xs[1].binding);
    assert_eq!(xs[0].binding, xs[2].binding);
    for (e, line) in xs.iter().zip([1, 3, 5]) {
        let span = e.span.unwrap();
        assert_eq!(
            src[..span.start as usize].matches('\n').count(),
            line,
            "{e:?}"
        );
    }
}

#[test]
fn events_agree_with_ordinary_execution_on_output_and_trap_sites() {
    let mut ws = workspace();
    for (src, expected, trapped) in [
        ("fn apply(f: Int -> Int, x: Int) -> Int = f(x)\nlet i = apply(x => x + 1, 1)\nprint(i)\nlet xs = [5]\nprint(xs[i])\n", "2\n", true),
        ("fn values() -> yields Int:\n    let xs = [7]\n    for i in 0..2: yield xs[i]\nfor x in values(): print(x)\n", "7\n", true),
        ("let xs = [2, 3]\nfor x in xs.map(x => x + 1): print(x)\n", "3\n4\n", false),
    ] {
        let file = set(&mut ws, src);
        let run = |record| {
            ws.snapshot().prepare_run(&file, Default::default(), record)
                .unwrap().unwrap().run(&Default::default()).0
        };
        let ordinary = run(false);
        let recorded = run(true);
        assert_eq!(ordinary.stdout, expected.as_bytes(), "{src}");
        assert_eq!(ordinary.stdout, recorded.stdout, "{src}");
        assert_eq!(ordinary.end, recorded.end, "{src}");
        assert_eq!(ordinary.stderr, recorded.stderr, "{src}");
        if trapped {
            assert!(matches!(ordinary.end, crate::RunEnd::Trap { at: Some(_), .. }), "{src}");
        } else {
            assert_eq!(ordinary.end, crate::RunEnd::Exit(0));
        }
    }
}

#[test]
fn a_full_recording_does_not_stop_the_program_or_report_stale_trap_locals() {
    let mut ws = workspace();
    let file = set(
        &mut ws,
        "var n = 0\nwhile n < 10001:\n    n += 1\nprint(n)\nlet a = [1]\nprint(a[5])\n",
    );
    let ordinary = ws
        .snapshot()
        .prepare_run(&file, Default::default(), false)
        .unwrap()
        .unwrap()
        .run(&Default::default())
        .0;
    let run = ws
        .snapshot()
        .prepare_run(&file, Default::default(), true)
        .unwrap()
        .unwrap();
    let (result, recording) = run.run(&Default::default());
    let recording = recording.unwrap();
    assert!(recording.truncated);
    assert_eq!(recording.events.len(), 10_000);
    assert_eq!(recording.events.last().unwrap().values, ["9999"]);
    assert_eq!(result.stdout, b"10001\n");
    assert_eq!(ordinary.end, result.end);
    assert_eq!(ordinary.stderr, result.stderr);
    assert!(!result.truncated);
    assert!(matches!(
        result.end,
        crate::RunEnd::Trap { at: Some(_), .. }
    ));
    assert!(!String::from_utf8(result.stderr)
        .unwrap()
        .contains("note: locals"));
}

/// A warm workspace answers as a cold one, and each is its own: a file set in one is in no other.
#[test]
fn a_warm_workspace_answers_as_a_cold_one_and_alone() {
    let text = "let x: Int = \"a\"\nprint(x)\n";
    let diags = |ws: &mut Workspace| {
        let f = set(ws, text);
        let s = ws.snapshot();
        let d = s.file(&f).unwrap().diagnostics(Depth::Full).unwrap();
        d
    };
    let mut warm = Workspace::closed_warm();
    assert_eq!(diags(&mut warm), diags(&mut Workspace::closed()));
    assert!(!diags(&mut warm).is_empty());
    let other = Workspace::closed_warm();
    assert!(other.snapshot().file(&FileId::new("program.cp")).is_none());
}

#[test]
fn a_type_error_is_full_but_not_syntax() {
    let mut ws = Workspace::closed();
    let f = set(&mut ws, "let x: Int = \"a\"\nprint(x)\n");
    let s = ws.snapshot();
    let file = s.file(&f).unwrap();
    assert_eq!(file.diagnostics(Depth::Syntax).unwrap(), vec![]);
    let full = file.diagnostics(Depth::Full).unwrap();
    assert_eq!(full.len(), 1, "{full:?}");
    assert_eq!(&file.text()[full[0].span.start as usize..][..3], "\"a\"");
}

#[test]
fn a_lambda_can_call_its_enclosing_multitest_function() {
    let mut ws = workspace();
    let src = "@!multitest
@memo(map)
fn best(c: Int) -> Int:
    if c == 0:
        return 0
    let g = (z: Int) => best(z)
    g(c - 1)
print(best(1))
";
    let f = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let file = snapshot.file(&f).unwrap();
    assert_eq!(file.diagnostics(Depth::Full).unwrap(), vec![]);

    // An unresolved call inside the lifted lambda still points at its name.
    let edited = src.replace("best(z)", "bset(z)");
    set(&mut ws, &edited);
    let snapshot = ws.snapshot();
    let file = snapshot.file(&f).unwrap();
    let full = file.diagnostics(Depth::Full).unwrap();
    let start = edited.find("bset").unwrap() as u32;
    assert_eq!(full.len(), 1, "{full:?}");
    let span = full[0].span;
    assert_eq!((span.start, span.end), (start, start + 4), "{full:?}");
}

#[test]
fn a_parse_error_is_a_syntax_diagnostic() {
    let mut ws = Workspace::closed();
    let f = set(&mut ws, "let x = (1 +\nprint(x)\n");
    let s = ws.snapshot();
    assert!(!s
        .file(&f)
        .unwrap()
        .diagnostics(Depth::Syntax)
        .unwrap()
        .is_empty());
}

/// `Depth::Syntax` is the file's parse alone: it runs no later query, and each of its
/// diagnostics is one `Depth::Full` gives too (audit S2).
#[test]
fn syntax_depth_reads_the_parse_alone() {
    for src in [
        "let x = (1 +\nprint(x)\n",
        "if true:\n\tprint(1)\n\tprint(2)\n",
        "print(\"a)\n",
        "print(1)\n",
    ] {
        let mut ws = Workspace::closed();
        let f = set(&mut ws, src);
        let s = ws.snapshot();
        let syntax = s.file(&f).unwrap().diagnostics(Depth::Syntax).unwrap();
        let ran: Vec<_> = (s.computed().unwrap().into_iter())
            .filter(|(q, n)| *n > 0 && *q != "parse")
            .collect();
        assert!(ran.is_empty(), "{src:?}: Syntax ran {ran:?}");
        let full = s.file(&f).unwrap().diagnostics(Depth::Full).unwrap();
        for d in &syntax {
            assert!(full.contains(d), "{src:?}: {d:?} not in {full:?}");
        }
        assert_eq!(
            syntax.is_empty(),
            src == "print(1)\n",
            "{src:?}: {syntax:?}"
        );
    }
}

#[test]
fn a_snapshot_keeps_its_revision_after_an_edit() {
    let mut ws = Workspace::closed();
    let f = set(&mut ws, "print(1)\n");
    let before = ws.snapshot();
    set(&mut ws, "print(\"a\" + 1)\n");
    let after = ws.snapshot();
    assert_eq!((before.revision(), after.revision()), (1, 2));
    let stale = before.file(&f).unwrap().diagnostics(Depth::Full);
    assert_eq!(
        stale,
        Err(crate::Cancelled),
        "an older snapshot never answers from newer inputs"
    );
    assert!(!after
        .file(&f)
        .unwrap()
        .diagnostics(Depth::Full)
        .unwrap()
        .is_empty());
    assert_eq!(&**before.file(&f).unwrap().text(), "print(1)\n");
}

#[test]
fn the_outline_keeps_items_around_a_broken_body() {
    use crate::SymbolKind;
    let mut ws = Workspace::closed();
    let text =
        "struct P(x: Int, y: Int)\n\nfn f(a: Int) -> Int:\n    a +\n\nenum E:\n    A\n    B\n";
    let f = set(&mut ws, text);
    let s = ws.snapshot();
    let outline = s.file(&f).unwrap().outline().unwrap();
    let names: Vec<_> = outline.iter().map(|i| (i.name.as_str(), i.kind)).collect();
    assert_eq!(
        names,
        [
            ("P", SymbolKind::Struct),
            ("f", SymbolKind::Function),
            ("E", SymbolKind::Enum)
        ]
    );
    let fields: Vec<_> = outline[0]
        .children
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(fields, ["x", "y"]);
    let variants: Vec<_> = outline[2]
        .children
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(variants, ["A", "B"]);
    let f_name = outline[1].name_range;
    assert_eq!(&text[f_name.start as usize..f_name.end as usize], "f");
}

#[test]
fn the_outline_lists_every_named_item() {
    use crate::SymbolKind;
    let mut ws = Workspace::closed();
    let text = "domain Town = 1..=4\nextern fn compare(a: Int, b: Int) -> Int\nmod m:\n    pub fn g() -> Int = 1\nuse m.{g}\n";
    let f = set(&mut ws, text);
    let s = ws.snapshot();
    let outline = s.file(&f).unwrap().outline().unwrap();
    let names: Vec<_> = outline.iter().map(|i| (i.name.as_str(), i.kind)).collect();
    assert_eq!(
        names,
        [
            ("Town", SymbolKind::TypeAlias),
            ("compare", SymbolKind::Function),
            ("m", SymbolKind::Module)
        ]
    );
    let inner: Vec<_> = (outline[2].children.iter())
        .map(|c| (c.name.as_str(), c.kind))
        .collect();
    assert_eq!(inner, [("g", SymbolKind::Function)]);
}

#[test]
fn an_empty_or_one_keyword_file_has_an_empty_outline() {
    let mut ws = Workspace::closed();
    for text in ["", "fn", "struct", "@cache"] {
        let f = set(&mut ws, text);
        assert_eq!(
            ws.snapshot().file(&f).unwrap().outline().unwrap(),
            [],
            "{text:?}"
        );
    }
}

/// Outline and folds read the parse the snapshot holds (audit S3): no query but `parse`
/// runs for them (the syntax diagnostics read only it too), and they agree with the one
/// `LineIndex` on every line break.
#[test]
fn outline_and_folds_read_the_parse_alone_on_every_line_break() {
    use crate::{Fold, FoldKind};
    let region = |start_line, end_line| Fold {
        start_line,
        end_line,
        kind: FoldKind::Region,
    };
    for brk in ["\n", "\r\n", "\r"] {
        let text = [
            "fn f(a: Int) -> Int:",
            "    let b = a",
            "    b",
            "",
            "print(f(1))",
            "",
        ]
        .join(brk);
        let mut ws = Workspace::closed();
        let f = set(&mut ws, &text);
        let s = ws.snapshot();
        let file = s.file(&f).unwrap();
        let outline = file.outline().unwrap();
        assert_eq!(outline.len(), 1, "{brk:?}: {outline:?}");
        let folds = file.folds().unwrap();
        if brk == "\r" {
            // A lone `\r` is a syntax error (R01.1.4) that the client still shows as a line
            // break, so the folds stand on the client's lines, not on one long line.
            let lines = file.line_index().line_count();
            assert!(!file.diagnostics(Depth::Syntax).unwrap().is_empty());
            assert!(!folds.is_empty(), "{folds:?}");
            assert!(folds.iter().all(|f| f.end_line < lines), "{folds:?}");
        } else {
            assert_eq!(folds, [region(0, 2)], "{brk:?}");
        }
        let ran: Vec<_> = (s.computed().unwrap().into_iter())
            .filter(|(q, n)| *n > 0 && *q != "parse")
            .collect();
        assert!(ran.is_empty(), "{brk:?}: outline and folds ran {ran:?}");
    }
}

#[test]
fn folds_cover_blocks_brackets_and_comment_runs() {
    use crate::{Fold, FoldKind};
    let mut ws = Workspace::closed();
    let text = "// one\n// two\nfn f(a: Int) -> Int:\n    let v = [\n        1,\n        2,\n    ]\n    a\n\nprint(f(1))\n";
    let f = set(&mut ws, text);
    let folds = ws.snapshot().file(&f).unwrap().folds().unwrap().to_vec();
    let fold = |start_line, end_line, kind| Fold {
        start_line,
        end_line,
        kind,
    };
    assert_eq!(
        folds,
        [
            fold(0, 1, FoldKind::Comment),
            fold(2, 7, FoldKind::Region),
            fold(3, 6, FoldKind::Region)
        ]
    );
}

#[test]
fn format_edits_give_the_formatted_text_and_refuse_broken_files() {
    let mut ws = Workspace::closed();
    let text = "let x=1\nprint( x )\n";
    let f = set(&mut ws, text);
    let s = ws.snapshot();
    let file = s.file(&f).unwrap();
    let mut out = text.to_string();
    for (span, new) in file.format_edits().unwrap().unwrap().iter().rev() {
        out.replace_range(span.start as usize..span.end as usize, new);
    }
    assert_eq!(out, file.format().unwrap());
    let f = set(&mut ws, &out);
    assert_eq!(
        ws.snapshot().file(&f).unwrap().format_edits().unwrap(),
        Some(vec![])
    );
    let f = set(&mut ws, "let x = (1\nprint(x)\n");
    assert_eq!(
        ws.snapshot().file(&f).unwrap().format_edits().unwrap(),
        None
    );
}

fn text(file: &FileId, text: &str) -> Change {
    Change::SetText {
        file: file.clone(),
        text: text.into(),
    }
}

/// Each of `files`' full diagnostics at the workspace's latest revision.
fn full(ws: &Workspace, files: &[&FileId]) -> Vec<Vec<cpl_diag::Diagnostic>> {
    let s = ws.snapshot();
    (files.iter())
        .map(|f| s.file(f).unwrap().diagnostics(Depth::Full).unwrap())
        .collect()
}

/// An edit reparses the file whose text changed, and nothing else.
#[test]
fn an_edit_reparses_only_the_file_it_changes() {
    let mut ws = Workspace::closed();
    let (a, b) = (FileId::new("a.cp"), FileId::new("b.cp"));
    let parsed = |ws: &Workspace| {
        full(ws, &[&a, &b]);
        ws.snapshot().computed().unwrap()["parse"]
    };
    ws.apply(vec![
        text(&a, "fn f() -> Int:\n    return 1\n"),
        text(&b, "fn g() -> Int:\n    return 2\n"),
    ]);
    let before = parsed(&ws);
    ws.apply(vec![text(
        &b,
        "fn g() -> Int:\n    return 3\n\nfn h() -> Int:\n    return 4\n",
    )]);
    assert_eq!(parsed(&ws) - before, 1);
}

/// A std module's own file answers the same alone as after programs that use that module, in
/// one workspace: what is checked first never changes another file's answer.
#[test]
fn slow_a_std_modules_own_file_answers_the_same_after_programs_that_use_it() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    let users = [
        "corpus/problems/ioi07p1/port.cp",
        "spec/conformance/std-models/search.cp",
        "spec/conformance/std-models/logical.cp",
    ]
    .map(FileId::new);
    for own in ["std/ops.cp", "std/search.cp"] {
        let file = FileId::new(own);
        let mut alone = Workspace::closed();
        alone.apply(vec![text(&file, &read(own))]);
        let mut ws = Workspace::closed();
        ws.apply(users.iter().map(|u| text(u, &read(u.path()))).collect());
        full(&ws, &users.iter().collect::<Vec<_>>());
        ws.apply(vec![text(&file, &read(own))]);
        assert_eq!(full(&alone, &[&file]), full(&ws, &[&file]), "{own}");
    }
}

/// Go to definition reaches a local's binder, a parameter, a field and a fn while the line
/// after the cursor is broken (editor/resolution.md §5, §7).
#[test]
fn definition_reaches_binders_params_fields_and_fns() {
    let src = "struct P(x: Int, y: Int)\n\nfn twice(v: Int) -> Int:\n    v * 2\n\nfn use_it(p: P, k: Int) -> Int:\n    let a = p.x + k\n    twice(a) +\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let at = |s: &str, k: usize| (src.find(s).unwrap() + k) as u32;
    let def = |at: u32| {
        let decl = api.declaration_at(at).unwrap()?;
        decl.at.map(|(_, span)| span.start)
    };
    assert_eq!(def(at("twice(a)", 6)), Some(at("let a", 4)), "a local");
    assert_eq!(def(at("+ k", 2)), Some(at("k: Int", 0)), "a parameter");
    assert_eq!(def(at("p.x", 2)), Some(at("x: Int", 0)), "a field");
    assert_eq!(def(at("twice(a)", 0)), Some(at("fn twice", 3)), "a fn");
    assert_eq!(def(at("let a", 1)), None, "a keyword");
}

/// A generic fn's `fields` walk is checked once, so its body's names resolve like any other's
/// (decision 756): its field, a local and a parameter.
#[test]
fn definition_reaches_names_in_a_generic_field_walk() {
    let src = "fn count<T>(x: T, k: Int) -> Int:\n    var n = 0\n    for f in fields(x):\n        let g = f\n        n += k\n    n\nprint(count((1, 2), 1))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let at = |s: &str, k: usize| (src.find(s).unwrap() + k) as u32;
    let def = |at: u32| {
        let decl = api.declaration_at(at).unwrap()?;
        decl.at.map(|(_, span)| span.start)
    };
    assert_eq!(def(at("= f\n", 2)), Some(at("f in", 0)), "the field");
    assert_eq!(def(at("n += k", 0)), Some(at("n = 0", 0)), "a local");
    assert_eq!(def(at("n += k", 5)), Some(at("k: Int", 0)), "a parameter");
}

/// Go to definition reaches a top-level value from a fn and from the top level, and a
/// top-level loop's variable (editor/resolution.md §2a, §5).
#[test]
fn definition_reaches_top_level_values() {
    let src =
        "let n = 3\n\nfn add(k: Int) -> Int:\n    k + n\n\nfor i in 0..n:\n    print(add(i))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let at = |s: &str, k: usize| (src.find(s).unwrap() + k) as u32;
    let def = |at: u32| {
        let decl = api.declaration_at(at).unwrap()?;
        decl.at.map(|(_, span)| span.start)
    };
    assert_eq!(def(at("k + n", 4)), Some(at("let n", 4)), "from a fn");
    assert_eq!(
        def(at("0..n", 3)),
        Some(at("let n", 4)),
        "from the top level"
    );
    assert_eq!(
        def(at("add(i)", 4)),
        Some(at("for i", 4)),
        "a top-level loop's variable"
    );
    assert_eq!(
        def(at("add(i)", 0)),
        Some(at("fn add", 3)),
        "a fn from the top level"
    );
}

/// Hover shows a fn's signature and doc, a local's type, a field and a parameter, while the
/// line after the cursor is broken (editor/features/hover.md §1, §3).
#[test]
fn hover_shows_signatures_types_and_docs() {
    let src = "struct P(x: Int, y: Int)\n\n/// Doubles `v`.\nfn twice(v: Int) -> Int:\n    v * 2\n\nfn use_it(p: P, k: Int) -> Int:\n    var a = p.x + k\n    twice(a) +\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let at = |s: &str, k: usize| (src.find(s).unwrap() + k) as u32;
    let shown = |at: u32| {
        let h = api.hover(at).unwrap()?;
        Some((h.title, h.ty, h.docs))
    };
    let twice = Some((
        "fn twice(v: Int) -> Int".to_string(),
        None,
        Some("Doubles `v`.".to_string()),
    ));
    assert_eq!(shown(at("twice(a)", 0)), twice, "a call");
    assert_eq!(shown(at("fn twice", 3)), twice, "a declaration");
    let int = Some("Int".to_string());
    assert_eq!(
        shown(at("twice(a)", 6)),
        Some(("var a".into(), int.clone(), None))
    );
    assert_eq!(shown(at("p.x", 2)), Some(("P.x: Int".into(), None, None)));
    assert_eq!(shown(at("+ k", 2)), Some(("k: Int".into(), int, None)));
    assert_eq!(shown(at("var a", 1)), None, "a keyword");
}

/// A generic call's hover says what the call made of each type parameter, as the program
/// writes it, and nothing of one it left open (handbook/design/ux/editor-hover.md).
#[test]
fn hover_says_what_a_call_solved() {
    let src = "fn pick<T, U>(a: T, b: U) -> T = a

fn use_it(k: Int) -> Int:
    pick(k, \"s\")

fn pass<T, U>(a: T, b: U) -> T = pick(a, b)

fn bad() -> Int:
    pick(1, nope)
";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let ty = |s: &str| api.hover(src.find(s).unwrap() as u32).unwrap().unwrap().ty;
    assert_eq!(ty("pick(k"), Some("T = Int, U = Str".into()));
    assert_eq!(ty("pick(a, b)"), None, "each left as declared");
    assert_eq!(
        ty("pick(1, nope)"),
        Some("T = Int".into()),
        "an error is not a type"
    );
    let seen = api
        .hover(src.find("a, b)").unwrap() as u32)
        .unwrap()
        .unwrap();
    assert_eq!(
        seen.ty,
        Some("T".into()),
        "a local's type as its fn writes it"
    );
}

/// A variable's uses are its declaration, the assignments that write it and the reads, in
/// order (editor/features/navigation.md §1).
#[test]
fn uses_tell_the_declaration_writes_and_reads() {
    use super::UseKind::{Decl, Read, Write};
    let src = "fn f(k: Int) -> Int:\n    var s = k\n    s += 1\n    s = s * 2\n    s\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let at = |s: &str, k: usize| (src.find(s).unwrap() + k) as u32;
    let decl = api.declaration_at(at("var s", 4)).unwrap().unwrap();
    let uses: Vec<_> = (api.uses(&decl).unwrap().into_iter())
        .map(|u| (u.range.start, u.kind))
        .collect();
    let want = vec![
        (at("var s", 4), Decl),
        (at("s += 1", 0), Write),
        (at("s = s", 0), Write),
        (at("s = s", 4), Read),
        (at("    s\n", 4), Read),
    ];
    assert_eq!(uses, want);
}

#[test]
fn completion_offers_a_holes_members_best_first() {
    let src = "struct P(x: Int, yx: Int, Xs: Int)\nimpl P:\n    fn norm(self) -> Int:\n        self.x\nfn use_it(p: P) -> Int:\n    let a = p.\n    p.X\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let after = |s: &str| (src.find(s).unwrap() + s.len()) as u32;
    let labels = |at: u32| {
        let got = api.complete(at).unwrap();
        assert!(!got.truncated);
        (got.items.iter())
            .map(|c| c.label.clone())
            .collect::<Vec<_>>()
    };
    let members = labels(after("= p."));
    // `self.x` names `x` elsewhere in the file, so it leads the fields.
    assert_eq!(members[..3], ["x", "Xs", "yx"], "named, then fields");
    assert!(members.contains(&"norm".to_string()), "{members:?}");
    assert!(
        !members.contains(&"adjacent".to_string()),
        "a Seq's: {members:?}"
    );
    let at = after("p.X");
    assert_eq!(
        labels(at),
        ["Xs", "x", "yx"],
        "prefix, caseless, subsequence"
    );
    let first = api.complete(at).unwrap().items.remove(0);
    assert_eq!(first.insert, (Span::new(at - 1, at), "Xs".to_string()));
    assert_eq!(first.kind, crate::CompletionKind::Field);
    assert_eq!(first.detail, "P.Xs: Int");
    let items = api.complete(after("= p.")).unwrap().items;
    let norm = items.iter().find(|c| c.label == "norm").unwrap();
    assert_eq!(norm.detail, "fn norm(self) -> Int");
    assert!(labels(after("fn use")).is_empty(), "off a hole");
    assert!(labels(u32::MAX).is_empty(), "past the text");
}

#[test]
fn member_completion_finds_the_operator_the_receiver_supports() {
    let mut ws = workspace();
    let mut complete = |src: &str| {
        let file = set(&mut ws, src);
        let snapshot = ws.snapshot();
        snapshot
            .file(&file)
            .unwrap()
            .complete(src.len() as u32)
            .unwrap()
            .items
    };
    let mask = "domain B = 0..4\ntype A = B.subsets\nlet a = A.full\n";
    let menu = complete(&format!("{mask}a."));
    assert!(menu.iter().take(8).any(|c| c.label == "contains"));
    assert!(!menu.iter().take(8).any(|c| c.label == "bitand"));
    for init in [mask, "let a = 0..4\n"] {
        let src = format!("{init}if a.in");
        let menu = complete(&src);
        let first = &menu[0];
        assert_eq!(first.label, "contains");
        assert_eq!(first.alias.as_ref().unwrap().name, "in");
        let end = src.len() as u32;
        assert_eq!(first.insert, (Span::new(end - 2, end), "contains".into()));
        assert_eq!(first.call_empty, Some(false));
    }
    // A list's linear scan shares the name, but doesn't implement the operator.
    let scan = complete("let a = [1, 2]\nif a.in");
    assert!(scan
        .iter()
        .any(|c| c.label == "contains" && c.alias.is_none()));
}

#[test]
fn completion_gives_a_member_its_doc_in_parts() {
    let src = "struct P(x: Int)\nimpl P:\n    /// The length, squared.\n    ///\n    /// short: squared length\n    /// cost: \\( O(1) \\)\n    fn norm(self) -> Int:\n        self.x * self.x\nfn use_it(p: P, xs: List<Int>) -> Int:\n    let a = p.\n    xs.\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let after = |s: &str| (src.find(s).unwrap() + s.len()) as u32;
    let item = |at: u32, label: &str| {
        let items = api.complete(at).unwrap().items;
        items.into_iter().find(|c| c.label == label).unwrap()
    };
    let card = item(after("= p."), "norm").card.unwrap();
    assert_eq!(card.short.as_deref(), Some("squared length"));
    assert_eq!(card.summary.as_deref(), Some("The length, squared."));
    let facts: Vec<_> = (card.facts.iter()).map(|f| (&*f.label, &*f.text)).collect();
    assert_eq!(facts, [("cost", "\\( O(1) \\)")]);
    let x = item(after("= p."), "x");
    assert_eq!(x.card.unwrap().members, Some(crate::CardMembers::Field));
    assert_eq!(x.gives.as_deref(), Some("Int"));
    assert_eq!(x.head.as_deref(), Some("P.x: Int"));
    assert_eq!(item(after("= p."), "norm").gives.as_deref(), Some("Int"));
    // A std member's parts come with it: no client needs the std text.
    let sort = item(after("    xs."), "sort").card.unwrap();
    assert!(sort.summary.is_some_and(|s| !s.is_empty()));
    assert!(sort.facts.iter().any(|f| f.label == "cost"));
}

#[test]
fn completion_offers_the_locals_and_params_a_name_sees() {
    let head = "fn tzz() -> Int:\n    1\nfn g(tally: Int) -> Int:\n    tally\nfn f(count: Int, cap: Int) -> Int:\n";
    let local = |c: &&crate::Completion| {
        matches!(
            c.kind,
            crate::CompletionKind::Local | crate::CompletionKind::Param
        )
    };
    let body = "    let total = 1\n    for i in 0..count:\n        let tiny = i\n";
    // One workspace, each source an edit of its program: std is checked once.
    let mut ws = workspace();
    for (tail, want) in [
        ("    t\n    total\n", &["total", "count"][..]),
        ("        t\n    total\n", &["tiny", "total", "count"][..]),
        (
            "        let total = 2\n        t\n    total\n",
            &["tiny", "total", "count"][..],
        ),
    ] {
        let src = format!("{head}{body}{tail}");
        let file = set(&mut ws, &src);
        let snapshot = ws.snapshot();
        let api = snapshot.file(&file).unwrap();
        let at = (src.rfind(" t\n").unwrap() + 2) as u32;
        let got = api.complete(at).unwrap();
        let labels: Vec<_> = got
            .items
            .iter()
            .filter(local)
            .map(|c| c.label.as_str())
            .collect();
        assert_eq!(labels, want, "{tail:?}");
        assert_eq!(got.items[0].label, want[0], "a local before a fn");
        let total = got.items.iter().find(|c| c.label == "total").unwrap();
        assert_eq!(total.detail, "let total: Int");
        assert_eq!(total.gives.as_deref(), Some("Int"));
        let count = got.items.iter().find(|c| c.label == "count").unwrap();
        assert_eq!(count.detail, "count: Int");
        let fns = got
            .items
            .iter()
            .filter(|c| c.kind == crate::CompletionKind::Function);
        let fns: Vec<_> = fns.map(|c| c.label.as_str()).collect();
        assert!(fns.contains(&"tzz") && !fns.contains(&"g"), "{fns:?}");
    }
}

#[test]
fn completion_offers_names_where_none_is_typed_yet() {
    let head = "fn tzz(n: Int) -> Int:\n    n\nfn f(count: Int) -> Int:\n    let total = 1\n";
    let mut failed = Vec::new();
    // One workspace, each source an edit of its program: std is checked once.
    let mut ws = workspace();
    for (tail, cursor) in [
        ("    let a = tzz(", "tzz("),
        ("    let a = tzz()\n    total\n", "tzz("),
        ("    let a = [total, ]\n    total\n", ", "),
        ("    let a = (\n    total\n", "("),
        ("    let a = \n    total\n", "= "),
        ("    let a = total + \n    total\n", "+ "),
        ("    let a = -\n    total\n", "-"),
    ] {
        let src = format!("{head}{tail}");
        let file = set(&mut ws, &src);
        let snapshot = ws.snapshot();
        let api = snapshot.file(&file).unwrap();
        let at = (src.rfind(cursor).unwrap() + cursor.len()) as u32;
        let got = api.complete(at).unwrap();
        let labels: Vec<_> = got.items.iter().map(|c| c.label.as_str()).collect();
        let fits = labels.get(..2) == Some(&["total", "count"][..]) && labels.contains(&"tzz");
        if !fits {
            failed.push(format!("{tail:?}: {:?}", labels.get(..5)));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
    let mut complete = |src: &str, after: &str| {
        let file = set(&mut ws, src);
        let at = (src.find(after).unwrap() + after.len()) as u32;
        ws.snapshot().file(&file).unwrap().complete(at).unwrap()
    };
    // A fn's params are no value: after its `(`, nothing.
    let got = complete(&format!("{head}    total\n"), "tzz(");
    assert_eq!(got, crate::Completions::default());
    // A name after `..` is a bare name, though a `.` comes before it.
    let got = complete(&format!("{head}    let a = 0..t\n    total\n"), "0..t");
    assert_eq!(got.items.first().map(|c| c.label.as_str()), Some("total"));
}

#[test]
fn argument_completions_follow_the_call_across_lines() {
    let mut ws = workspace();
    let mut labels = |src: &str| {
        let at = src.find('|').unwrap() as u32;
        let file = set(&mut ws, &src.replace('|', ""));
        let got = ws.snapshot().file(&file).unwrap().complete(at).unwrap();
        got.items
            .into_iter()
            .filter(|item| item.insert.1.ends_with(": "))
            .collect::<Vec<_>>()
    };
    let head = "fn join(first: Int, lift: Int, finish: Int) -> Int = first + lift + finish\n";
    let call = format!("{head}print(join(min(1, 2),\n    li|, finish: 3))\n");
    let items = labels(&call);
    assert_eq!(items.len(), 1);
    let lift = &items[0];
    assert_eq!(lift.sort, 0);
    assert_eq!(lift.detail, "lift: Int");
    assert_eq!(lift.insert.1, "lift: ");
    assert_eq!(lift.insert.0.start as usize, call.find("li|").unwrap());
    assert_eq!(lift.insert.0.end as usize, call.find('|').unwrap());
    let blank = labels(&call.replace("li|", "|"));
    assert_eq!(blank.len(), 1);
    assert_eq!(blank[0].label, "lift:");
    for src in [
        "join(1, lift: li|)",
        "join(1, 2 + li|)",
        "join(1, lift: 2, li|)",
        "join(1, (2, li|))",
    ] {
        assert!(labels(&format!("{head}{src}\n")).is_empty(), "{src}");
    }
    let methods = labels("let xs = [1, 2]\nlet ys = xs.sorted(\n    |");
    assert!(methods.iter().any(|c| c.label == "by:"));
    assert!(methods.iter().any(|c| c.label == "cmp:"));
    assert!(methods.iter().all(|c| c.label != "self:"));
}

#[test]
fn completion_survives_unfinished_calls_and_brackets() {
    let head =
        "struct P(x: Int, y: Int)\nfn g(a: Int, b: Int) -> Int:\n    a + b\nfn f(p: P) -> Int:\n";
    let mut failed = Vec::new();
    // One workspace, each source an edit of its program: std is checked once.
    let mut ws = workspace();
    for (body, cursor) in [
        ("    let a = g(p.\n    1\n", "g(p."),
        ("    let a = g(1, p.\n    1\n", ", p."),
        ("    let a = [p.x, p.\n    1\n", ", p."),
        ("    let a = p.x + p.\n    1\n", "+ p."),
        ("    if p.\n    1\n", "if p."),
        ("    p.", "    p."),
        ("    let a = g(p.)\n    1\n", "g(p."),
        ("    let a = [p.x, p.]\n    1\n", ", p."),
        ("    let a = g(1, p.)\n    1\n", ", p."),
    ] {
        let src = format!("{head}{body}");
        let file = set(&mut ws, &src);
        let snapshot = ws.snapshot();
        let api = snapshot.file(&file).unwrap();
        let at = (src.rfind(cursor).unwrap() + cursor.len()) as u32;
        let got = api.complete(at).unwrap();
        let labels: Vec<_> = got.items.iter().map(|c| c.label.as_str()).collect();
        if labels.get(..2) != Some(&["x", "y"][..]) {
            failed.push(format!("{body:?}: {labels:?}"));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Renaming both the declaration and its use creates fresh item identities. After
/// warmup, the number of held answers must stop growing even while the file stays open.
#[test]
fn renames_in_an_open_file_stop_accumulating_answers() {
    let mut ws = workspace();
    let mut rename = |i| {
        let file = set(&mut ws, &format!("fn f{i}() -> Int = {i}\nprint(f{i}())\n"));
        let s = ws.snapshot();
        let f = s.file(&file).unwrap();
        assert!(f.diagnostics(Depth::Full).unwrap().is_empty());
        assert!(f.hover(3).unwrap().is_some());
        ws.db.keys().values().sum::<usize>()
    };
    let warm = (0..48).map(&mut rename).max().unwrap();
    let later = (48..64).map(rename).max().unwrap();
    assert!(
        later <= warm,
        "held {later} answers after warming up to {warm}"
    );
}

/// A removed file's answers go with it: opening, checking, running and closing many programs
/// in one workspace leaves about as many answers held as after the first.
#[test]
fn a_removed_files_answers_are_dropped() {
    let mut ws = Workspace::closed();
    let cycle = |ws: &mut Workspace, i: usize| {
        let f = FileId::new(&format!("p{i}.cp"));
        let src = format!("fn f(x: Int) -> Int:\n    return x + {i}\n\nprint(f(read()))\n");
        ws.apply(vec![text(&f, &src)]);
        let s = ws.snapshot();
        assert_eq!(
            s.file(&f).unwrap().diagnostics(Depth::Full).unwrap(),
            vec![]
        );
        let input = crate::RunInput {
            stdin: b"1\n".to_vec(),
            limits: Default::default(),
        };
        let ran = s
            .program(&f)
            .unwrap()
            .unwrap()
            .run(input, &Default::default());
        assert_eq!(ran.stdout, format!("{}\n", 1 + i).into_bytes());
        ws.apply(vec![Change::Remove { file: f }]);
    };
    let held = |ws: &Workspace| ws.db.keys();
    cycle(&mut ws, 0);
    let one = held(&ws);
    for i in 1..=8 {
        cycle(&mut ws, i);
    }
    let grew: Vec<_> = (held(&ws).into_iter())
        .filter(|(q, n)| *n > one.get(q).copied().unwrap_or(0))
        .collect();
    assert_eq!(grew, vec![], "answers held after 1 program: {one:?}");
}

/// `edits` written over `text`.
fn applied(text: &str, edits: &[super::Edit]) -> String {
    let mut out = text.to_string();
    for e in edits.iter().rev() {
        out.replace_range(e.range.start as usize..e.range.end as usize, &e.text);
    }
    out
}

/// A rename writes every name of a declaration again, labels included, and refuses a name
/// that would change what another name means (editor/features/navigation.md §1).
#[test]
fn rename_writes_every_name_and_refuses_a_conflict() {
    use super::RenameError::{Conflict, InvalidName, NotInWorkspace, Unchanged};
    let src = "fn area(w: Int, h: Int) -> Int = w * h\nfn f(k: Int) -> Int:\n    let s = area(k, h: 2)\n    let t = s + 1\n    max(t, s)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let at = |s: &str, k: usize| (src.find(s).unwrap() + k) as u32;
    let decl = |s: &str, k: usize| api.declaration_at(at(s, k)).unwrap().unwrap();
    let renamed = |s: &str, k: usize, to: &str| api.rename(&decl(s, k), to).unwrap();
    let s = renamed("let s", 4, "total").unwrap();
    assert_eq!(
        applied(src, &s),
        src.replace("let s =", "let total =")
            .replace("= s + 1", "= total + 1")
            .replace("max(t, s)", "max(t, total)")
    );
    let w = renamed("w: Int", 0, "width").unwrap();
    assert_eq!(
        applied(src, &w),
        src.replace("w: Int", "width: Int")
            .replace("w * h", "width * h")
    );
    let h = renamed("h: Int", 0, "height").unwrap();
    assert_eq!(
        applied(src, &h),
        src.replace("h: Int", "height: Int")
            .replace("w * h", "w * height")
            .replace("h: 2", "height: 2")
    );
    assert!(matches!(renamed("let s", 4, "t"), Err(Conflict { .. })));
    assert_eq!(renamed("area(k", 0, "fn"), Err(InvalidName));
    assert_eq!(renamed("area(k", 0, "a b"), Err(InvalidName));
    assert_eq!(renamed("area(k", 0, "area"), Err(Unchanged));
    assert_eq!(renamed("max(", 0, "biggest"), Err(NotInWorkspace));
}

/// A declaration named at an older revision is renamed again by its key, and is stale once no
/// name names it.
#[test]
fn rename_of_an_older_answer_finds_the_declaration_again() {
    let src = "fn f(k: Int) -> Int:\n    let s = k\n    s\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let old = ws.snapshot();
    let decl = (old.file(&file).unwrap().declaration_at(30).unwrap()).unwrap();
    set(&mut ws, &format!("{src}print(f(1))\n"));
    let now = ws.snapshot();
    let edits = now.file(&file).unwrap().rename(&decl, "t").unwrap();
    assert_eq!(edits.map(|e| e.len()), Ok(2));
    set(&mut ws, "fn f(k: Int) -> Int = k\n");
    let gone = ws.snapshot();
    let stale = gone.file(&file).unwrap().rename(&decl, "t").unwrap();
    assert_eq!(stale, Err(super::RenameError::Stale));
}

/// A struct renamed is renamed where a signature or an annotation writes its name, and where a
/// call builds it.
#[test]
fn rename_of_a_struct_writes_its_type_names() {
    let src = "struct P:\n    x: Int\nfn f(p: P) -> P:\n    let q: P = P(x: p.x)\n    q\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let decl = api.declaration_at(7).unwrap().unwrap();
    let edits = api.rename(&decl, "Point").unwrap().unwrap();
    assert_eq!(applied(src, &edits), src.replace('P', "Point"));
}

/// A top-level domain renamed is renamed where a type, a loop, a member call, a type
/// argument and a conversion name it.
#[test]
fn rename_of_a_domain_writes_its_uses() {
    let src = "domain V = 1..=3\nlet a: [V]Int = [V] _ => 0\nfor v in V:\n    print(a[v])\nprint(V.count)\nvar d = Dsu<V>()\nprint(d.count)\nprint(V(2))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let decl = api.declaration_at(7).unwrap().unwrap();
    let edits = api.rename(&decl, "W").unwrap().unwrap();
    assert_eq!(applied(src, &edits), src.replace('V', "W"));
}

/// An alias renamed is renamed where a type and a call name it, not where its type is named.
#[test]
fn rename_of_an_alias_writes_its_uses() {
    let src = "struct P:\n    x: Int\ntype Q = P\nfn f(q: Q) -> Q:\n    let r: List<Q> = [q, Q(x: 1)]\n    r[0]\nprint(f(P(x: 2)).x)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let decl = api
        .declaration_at(src.find("Q").unwrap() as u32)
        .unwrap()
        .unwrap();
    let edits = api.rename(&decl, "R").unwrap().unwrap();
    assert_eq!(applied(src, &edits), src.replace('Q', "R"));
}

/// A domain renamed to a lower-case name is refused where `Dsu<v>()` would read as `<` and `>`.
#[test]
fn rename_that_changes_how_a_use_parses_is_refused() {
    let src = "domain V = 1..=4\nvar joined = Dsu<V>()\njoined.unite(V.first!, V.first!)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let decl = api.declaration_at(7).unwrap().unwrap();
    assert!(matches!(
        api.rename(&decl, "v").unwrap(),
        Err(super::RenameError::Conflict { .. })
    ));
}

/// A struct renamed is renamed where another struct's field types name it.
#[test]
fn rename_of_a_struct_writes_its_field_type_uses() {
    let src = "struct P:\n    x: Int\nstruct Q:\n    p: P\n    ps: List<P>\nprint(Q(p: P(x: 1), ps: []).p.x)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let decl = api.declaration_at(7).unwrap().unwrap();
    let edits = api.rename(&decl, "R").unwrap().unwrap();
    assert_eq!(applied(src, &edits), src.replace('P', "R"));
}

/// A struct renamed is renamed in the headers of its trait and inherent impls.
#[test]
fn rename_of_a_struct_writes_its_impl_headers() {
    let src = "struct P:\n    x: Int\nimpl Show for P:\n    fn show(self) -> Str = \"p{self.x}\"\nimpl P:\n    fn twice(self) -> Int = self.x * 2\nprint(P(x: 1).twice(), P(x: 2))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let decl = api.declaration_at(7).unwrap().unwrap();
    let edits = api.rename(&decl, "R").unwrap().unwrap();
    assert_eq!(applied(src, &edits), src.replace('P', "R"));
}

/// Each name gets the token of what it names; a name std or core declares is marked so.
#[test]
fn highlights_say_what_each_name_names() {
    use crate::TokenKind as K;
    let src = "struct P:\n    x: Int\nfn f(p: P) -> Int:\n    let y = p.x\n    y\nprint(f(P(x: 1)), max(1, 2))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let got: Vec<_> = (api.highlights().unwrap().into_iter())
        .map(|h| {
            let text = &src[h.range.start as usize..h.range.end as usize];
            (text, h.kind, h.mods.declaration, h.mods.default_library)
        })
        .collect();
    assert_eq!(
        got,
        [
            ("P", K::Type, true, false),
            ("x", K::Property, true, false),
            ("Int", K::Type, false, true),
            ("f", K::Function, true, false),
            ("p", K::Parameter, true, false),
            ("P", K::Type, false, false),
            ("Int", K::Type, false, true),
            ("y", K::Variable, true, false),
            ("p", K::Parameter, false, false),
            ("x", K::Property, false, false),
            ("y", K::Variable, false, false),
            ("print", K::Function, false, true),
            ("f", K::Function, false, false),
            ("P", K::Type, false, false),
            ("x", K::Property, false, false),
            ("max", K::Function, false, true),
        ]
    );
}

/// A `let` variable is `readonly` at every name of it and a `var` one `mutable`.
#[test]
fn highlights_say_how_a_variable_was_bound() {
    let src = "var t = 0\nlet c = 1\nt = t + c\nprint(t)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let got: Vec<_> = (api.highlights().unwrap().into_iter())
        .filter(|h| h.kind == crate::TokenKind::Variable)
        .map(|h| {
            let text = &src[h.range.start as usize..h.range.end as usize];
            (text, h.mods.readonly, h.mods.mutable)
        })
        .collect();
    let (t, c) = (("t", false, true), ("c", true, false));
    assert_eq!(got, [t, c, t, t, c, t]);
}

/// A contextual word the syntax reads as a keyword is a `Keyword` token, in place among the
/// names, and no name: no hover, no declaration; a name spelled so is still a name.
#[test]
fn contextual_keywords_are_highlighted_as_keywords() {
    use crate::TokenKind as K;
    let src = "var best = 0\nlet by = 2\nrepeat 3:\n    best max= by\nfor i in 0..9 by by:\n    print(i)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let lit = api.highlights().unwrap();
    let got: Vec<_> = (lit.iter())
        .map(|h| (&src[h.range.start as usize..h.range.end as usize], h.kind))
        .filter(|(_, k)| *k == K::Keyword)
        .collect();
    assert_eq!(
        got,
        [
            ("repeat", K::Keyword),
            ("max", K::Keyword),
            ("by", K::Keyword)
        ]
    );
    assert!(lit.windows(2).all(|w| w[0].range.end <= w[1].range.start));
    let repeat = src.find("repeat").unwrap() as u32;
    assert_eq!(api.hover(repeat).unwrap(), None);
    assert_eq!(api.declaration_at(repeat).unwrap(), None);
    let by_name = src.rfind("by").unwrap() as u32;
    let named = lit
        .iter()
        .find(|h| h.range.start == by_name)
        .map(|h| h.kind);
    assert_eq!(named, Some(K::Variable));
}

/// A one-line fn's hover shows its signature, not its `= body`.
#[test]
fn hover_on_a_one_line_fn_shows_no_body() {
    let src = "fn twice(v: Int) -> Int = v * 2\nprint(twice(1))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let at = src.rfind("twice").unwrap() as u32;
    let title = api.hover(at).unwrap().unwrap().title;
    assert_eq!(title, "fn twice(v: Int) -> Int");
}

/// A std name's declaration is where std's module text writes it, which `source` reads.
#[test]
fn a_std_names_declaration_is_in_its_module_text() {
    let src = "let g = gcd(4, 6)\nprint(g)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let decl = api
        .declaration_at(src.find("gcd").unwrap() as u32)
        .unwrap()
        .unwrap();
    assert!(decl.std);
    let (at, span) = decl.at.unwrap();
    assert_eq!(at.path(), "std/math.cp");
    let text = snapshot.source(&at).unwrap().unwrap();
    assert_eq!(&text[span.start as usize..span.end as usize], "gcd");
    let local = api
        .declaration_at(src.rfind('g').unwrap() as u32)
        .unwrap()
        .unwrap();
    assert_eq!((local.std, local.at.map(|(f, _)| f)), (false, Some(file)));
}

#[test]
fn hover_shows_a_core_type_by_its_builtin_doc() {
    let src = "fn f(c: Int) -> Int = c\nlet b: Bool = f(1) > 0\nprint(b, Int(b))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let hover = |s: &str| api.hover(src.find(s).unwrap() as u32).unwrap().unwrap();
    for (at, title) in [
        ("Int)", "type Int"),
        ("Int =", "type Int"),
        ("Bool", "type Bool"),
        ("Int(b)", "type Int"),
    ] {
        let h = hover(at);
        assert_eq!(h.title, title, "{at}");
        assert!(h.docs.is_some_and(|d| !d.is_empty()), "{at} has its doc");
    }
}

#[test]
fn hover_shows_an_alias_and_a_domain_by_their_lines() {
    let src = "let n: 1..=9 = read()\n/// The cities.\ndomain City = 1..=n\ntype Cost = (City, Int)\nfn f(c: City) -> Cost = (c, 1)\nprint(f(City.first!).1)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let title = |s: &str| {
        let h = api.hover(src.find(s).unwrap() as u32).unwrap()?;
        Some((h.title, h.docs))
    };
    let city = Some((
        "domain City = 1..=n".to_string(),
        Some("The cities.".to_string()),
    ));
    let cost = Some(("type Cost = (City, Int)".to_string(), None));
    assert_eq!(title("City = "), city, "a domain's declaration");
    assert_eq!(title("City) ->"), city, "a domain written in a type");
    assert_eq!(title("Cost = "), cost, "an alias's declaration");
    assert_eq!(title("Cost = (c"), cost, "an alias written in a type");
}

/// `let (a, b): (Int, Int) = read()` calls `read` once per part; its name still hovers.
#[test]
fn hover_shows_a_call_read_part_by_part() {
    let src = "let (a, b): (Int, Int) = read()\nprint(a + b)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let h = api
        .hover(src.find("read").unwrap() as u32)
        .unwrap()
        .unwrap();
    assert!(h.title.starts_with("pub fn read<T: Read>("), "{}", h.title);
}

/// `Interner<Str>()`: a call with written type arguments still resolves its callee's name.
#[test]
fn hover_shows_a_call_with_written_type_arguments() {
    let src = "struct Box<T>:\n    v: ?T\nvar b = Box<Int>(None)\nvar xs = List<Int>()\nxs.push(1)\nprint(xs.len, b.v)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    for at in ["Box<Int>", "List<Int>"] {
        let at = src.find(at).unwrap() as u32;
        let h = api.hover(at).unwrap();
        assert!(h.is_some_and(|h| !h.title.is_empty()), "{at}");
        assert!(api.name_at(at).unwrap().is_some(), "{at}");
    }
}

#[test]
fn multiline_decorators_do_not_hide_the_functions_doc() {
    let src = "use std.graph.*\ndomain V = 0..2\ndomain E = 0..1\nlet es: [E](u: V, v: V, w: Int) = [(u: 0, v: 1, w: 4)]\nlet p = dijkstra(Graph.directed(es), from: [(V(0), 0)])\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let at = src.find("dijkstra").unwrap() as u32;
    let card = api.hover(at).unwrap().unwrap().card.unwrap();
    assert_eq!(card.examples.len(), 3);
    assert!(card.related.iter().any(|r| r.name == "bfs"));
    let items = api.complete(at + 4).unwrap().items;
    let entry = items.iter().find(|i| i.label == "dijkstra").unwrap();
    assert_eq!(entry.card.as_ref().unwrap().examples, card.examples);
}

#[test]
fn hover_and_completion_share_the_public_fields_of_the_resolved_result() {
    let src = "use std.graph.*\ndomain V = 0..2\nlet g: [V]List<V> = [[1], []]\nlet p = bfs(g, from: [V(0)])\nprint(p.dist[1] ?? -1)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let at = src.find("bfs").unwrap() as u32;
    let hover = api.hover(at).unwrap().unwrap().card.unwrap();
    let items = api.complete(at + 3).unwrap().items;
    let item = items.iter().find(|i| i.label == "bfs").unwrap();
    let Some(crate::CardMembers::Returns(offered)) = &item.card.as_ref().unwrap().members else {
        panic!("no result on bfs completion")
    };
    let Some(crate::CardMembers::Returns(fields)) = hover.members else {
        panic!("{hover:?}")
    };
    assert_eq!(&*fields.owner.module, "std.graph");
    assert_eq!(&*fields.owner.name, "Paths");
    assert_eq!(fields.owner, offered.owner);
    assert_eq!(fields.methods, offered.methods);
    let path = fields.methods.iter().find(|m| m.name == "path").unwrap();
    assert_eq!(path.params, ["t"]);
    assert!(path.cost.as_ref().unwrap().contains("path length"));
    let names: Vec<_> = fields.rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["dist", "back"]);
    assert_eq!(fields.rows[0].ty, "[V]?Int");
    assert_eq!(fields.rows[0].text, offered.rows[0].text);
    assert!(fields.rows[0]
        .text
        .as_ref()
        .unwrap()
        .contains("unreachable"));
    assert!(fields.rows[1]
        .text
        .as_ref()
        .unwrap()
        .contains("previous vertex"));
    let p = api
        .hover(src.find("p.dist").unwrap() as u32)
        .unwrap()
        .unwrap();
    assert_eq!(
        p.card.unwrap().members,
        Some(crate::CardMembers::Fields(fields))
    );
}

/// A generic struct's field reads as declared, `Box.v: ?T`, never the checker's `?T0`.
#[test]
fn hover_shows_a_fields_type_by_its_structs_parameter_names() {
    let src = "struct Box<K, T>:\n    pub v: [K]?T\nlet b = Box<0..2, Int>([None, Some(1)])\nprint(b.v[1] ?? 0)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let h = api
        .hover(src.rfind(".v").unwrap() as u32 + 1)
        .unwrap()
        .unwrap();
    assert_eq!(h.title, "Box.v: [K]?T");
}

#[test]
fn hover_shows_a_getter_whose_decorator_shares_its_line() {
    let src = "let xs = [3, 1, 2]\nfor (a, b) in xs.adjacent:\n    print(abs(a - b))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let hover = |s: &str| api.hover(src.find(s).unwrap() as u32).unwrap().unwrap();
    for (at, head) in [
        ("adjacent", "@get pub fn adjacent<"),
        ("abs", "@get pub fn abs<"),
    ] {
        let h = hover(at);
        assert!(h.title.starts_with(head), "{at}: {}", h.title);
    }
}

#[test]
fn hover_shows_the_parameter_a_label_names() {
    let src = "fn f(h: Int) -> Int = h\nlet xs = [3, 1]\nprint(f(h: 2), xs.max(by: x => -x)!)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let hover = |s: &str| api.hover(src.find(s).unwrap() as u32).unwrap().unwrap();
    assert_eq!(hover("h: 2").title, "h: Int");
    assert!(
        hover("by:").title.starts_with("by: "),
        "{}",
        hover("by:").title
    );
}

#[test]
fn hover_shows_a_method_that_writes_a_cell() {
    let src = "var by: [3]List<Int> = []\nby[0].push(1)\nprint(by[0].len)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let h = api
        .hover(src.find("push").unwrap() as u32)
        .unwrap()
        .unwrap();
    assert!(h.title.contains("fn push"), "{}", h.title);
}

#[test]
fn hover_shows_a_fn_called_on_a_type_without_self() {
    let src = "domain I = 1..=4\nfn flip<D: Domain>(i: D) -> D = D.nth(D.count - 1 - i.ord)\nprint(flip(I.nth(1)).ord)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    for (at, k) in [("nth(D", 0), ("count", 0), ("nth(1", 0)] {
        let at = src.match_indices(at).nth(k).unwrap().0 as u32;
        let h = api.hover(at).unwrap();
        assert!(h.is_some_and(|h| h.title.contains("fn ")), "{at}");
    }
}

#[test]
fn hover_shows_a_type_before_its_fn_and_a_test_fold() {
    let src = "struct P(x: Int)\nimpl P:\n    fn origin() -> P = P(0)\nlet xs = [3, 1]\nprint(P.origin().x, List<Int>.new().len, any(x > 1 for x in xs))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let hover = |s: &str| api.hover(src.find(s).unwrap() as u32).unwrap().unwrap();
    assert!(
        hover("P.origin").title.contains("P"),
        "{}",
        hover("P.origin").title
    );
    assert!(hover("origin()").title.contains("fn origin"));
    assert!(hover("List<Int>.").title.contains("List"));
    assert!(
        hover("any").title.contains("fn any"),
        "{}",
        hover("any").title
    );
}

#[test]
fn hover_shows_a_record_field_where_its_type_or_value_names_it() {
    let src = "let e: (u: Int, v: Int) = (u: 1, v: 2)\nprint(e.u + e.v)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let field = |at: usize| api.hover(at as u32).unwrap().map(|h| h.title);
    let (written, set_, read) = (
        src.find("u:").unwrap(),
        src.find("u: 1").unwrap(),
        src.find("e.u").unwrap() + 2,
    );
    assert_eq!(field(written), field(read));
    assert_eq!(field(set_), field(read));
    assert!(field(read).is_some());
    let (_, decl) = api.name_at(written as u32).unwrap().unwrap();
    let uses = api.uses(&decl).unwrap();
    assert_eq!(uses.len(), 3, "{uses:?}");
}

#[test]
fn hover_shows_a_record_field_an_alias_writes() {
    let src =
        "type At = (col: Int, row: Int)\nlet a: At = (col: 1, row: 2)\nprint(a.col + a.row)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let field = |at: usize| api.hover(at as u32).unwrap().map(|h| h.title);
    let (written, read) = (src.find("col:").unwrap(), src.find("a.col").unwrap() + 2);
    assert!(field(read).is_some());
    assert_eq!(field(written), field(read));
    let lights = api.highlights().unwrap();
    assert!(
        lights.iter().any(|h| h.range.start == written as u32),
        "{lights:?}"
    );
}

#[test]
fn hover_shows_the_types_an_alias_writes() {
    let src = "struct P(x: Int)\ntype Z = Mod<998244353>\ntype Q = (P, Z)\nlet q: Q = (P(1), Z(2))\nprint(q.0.x)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let hover = |s: &str| {
        api.hover(src.find(s).unwrap() as u32)
            .unwrap()
            .unwrap()
            .title
    };
    assert!(hover("Mod<").contains("Mod"), "{}", hover("Mod<"));
    assert!(hover("P, Z").contains("struct P"), "{}", hover("P, Z"));
    assert!(hover("Z)\n").contains("Z"), "{}", hover("Z)\n"));
    let (_, decl) = api
        .name_at(src.find("P, Z").unwrap() as u32)
        .unwrap()
        .unwrap();
    assert_eq!(api.uses(&decl).unwrap().len(), 3);
}

#[test]
fn a_const_is_a_name_with_a_declaration() {
    let src = "const NEG = -5\nfn f() -> Int = NEG\nprint(f(), NEG)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let used = src.rfind("NEG").unwrap() as u32;
    let title = api.hover(used).unwrap().unwrap().title;
    assert!(title.contains("const NEG"), "{title}");
    let (_, decl) = api.name_at(used).unwrap().unwrap();
    assert_eq!(api.uses(&decl).unwrap().len(), 3);
    let lit = api.highlights().unwrap();
    assert!(lit.iter().any(|h| h.range.start == used), "{lit:?}");
}

#[test]
fn rename_of_a_const_writes_its_uses_in_types_too() {
    let src = "const MOD = 7\ntype Z = Mod<MOD>\nfn f() -> Int = MOD\nprint(Z(3), f(), MOD)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let decl = api.declaration_at(6).unwrap().unwrap();
    let edits = api.rename(&decl, "MOE").unwrap().unwrap();
    assert_eq!(applied(src, &edits), src.replace("MOD", "MOE"));
}

#[test]
fn a_value_ending_a_range_type_is_a_use_of_it() {
    let src = "const CAP = 9\nlet n: Int = read()\nlet a: [n](need: 0..=n, p: 0..CAP) = read()\nprint(n, CAP, a[0].need)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let uses = |at: usize| {
        let (_, decl) = api.name_at(at as u32).unwrap().unwrap();
        api.uses(&decl).unwrap().len()
    };
    assert_eq!(uses(src.find("=n,").unwrap() + 1), 4);
    assert_eq!(uses(src.find("CAP)").unwrap()), 3);
    let title = api
        .hover(src.find("CAP)").unwrap() as u32)
        .unwrap()
        .unwrap()
        .title;
    assert!(title.contains("const CAP"), "{title}");
}

#[test]
fn a_type_parameter_is_a_name_with_a_declaration() {
    let src = "fn flip<D: Index>(i: D) -> D = D.nth(D.count - 1 - i.ord)\ndomain V = 0..4\nprint(flip(V(1)).ord)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let declared = src.find("D:").unwrap() as u32;
    let (_, decl) = api.name_at(declared).unwrap().unwrap();
    let uses = api.uses(&decl).unwrap();
    assert_eq!(uses.len(), 5, "{uses:?}");
    let used = src.find("D.nth").unwrap() as u32;
    let title = api.hover(used).unwrap().unwrap().title;
    assert_eq!(title, "D: Index");
    let lit = api.highlights().unwrap();
    assert!(lit.iter().any(|h| h.range.start == used), "{lit:?}");
}

#[test]
fn a_use_line_names_what_it_imports() {
    let src = "use std.marks.{Interner}\nfn ids(t: Interner<Str>) -> Int = t.len()\nprint(ids(Interner<Str>()))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let imported = src.find("Interner}").unwrap() as u32;
    let used = src.find("Interner<").unwrap() as u32;
    let decl = |at: u32| api.name_at(at).unwrap().unwrap().1;
    assert_eq!(decl(imported), decl(used));
    let title = api.hover(imported).unwrap().unwrap().title;
    assert!(title.contains("Interner"), "{title}");
    let lit = api.highlights().unwrap();
    assert!(lit.iter().any(|h| h.range.start == imported), "{lit:?}");
}

#[test]
fn a_variant_pattern_names_its_enum_and_variant() {
    let src = "enum Side: Left | Right\nfn flip(s: Side) -> Side = match s:\n    Side.Left => Side.Right\n    Side.Right => Side.Left\nprint(flip(Side.Left) == Side.Right)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let decl = |at: usize| api.name_at(at as u32).unwrap().unwrap().1;
    let pattern = src.find("Side.Left =>").unwrap();
    assert_eq!(decl(pattern), decl(src.find("Side:").unwrap()));
    assert_eq!(decl(pattern + 5), decl(src.find("Left |").unwrap()));
    assert_eq!(api.uses(&decl(pattern + 5)).unwrap().len(), 4);
}

#[test]
fn each_local_of_a_memo_fn_is_its_own_declaration() {
    let src = "@memo(array)\nfn ways(total: 0..=20, parts: 0..=6) -> Int:\n    if parts == 0: return Int(total == 0)\n    let left = total - parts\n    ways(total - 1, parts - 1) + left\nprint(ways(5, 2))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let decl = |w: &str| api.name_at(src.find(w).unwrap() as u32).unwrap().unwrap().1;
    assert_eq!(decl("total:"), decl("total =="));
    assert_eq!(decl("left ="), decl("left\n"));
    assert_ne!(decl("total:"), decl("parts:"));
    assert_ne!(decl("total:"), decl("left ="));
    assert_eq!(api.uses(&decl("total:")).unwrap().len(), 4);
}

#[test]
fn a_member_type_names_its_struct_and_domain() {
    let src = "domain Town = 0..5\nvar later: [Town.cuts]Int = 0\nprint(later[Town.cuts.first!])\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let at = |w: &str| src.find(w).unwrap() as u32;
    let decl = |at: u32| api.name_at(at).unwrap().unwrap().1;
    assert_eq!(decl(at("Town.cuts]")), decl(at("Town =")));
    assert_eq!(decl(at("cuts.first")), decl(at("cuts]")));
    assert_eq!(decl(at("Town.cuts.")), decl(at("Town =")));
    let title = api.hover(at("cuts]")).unwrap().unwrap().title;
    assert!(title.contains("Cut"), "{title}");
    let lit = api.highlights().unwrap();
    assert!(lit.iter().any(|h| h.range.start == at("cuts]")), "{lit:?}");
    let cut_off = set(&mut ws, "domain Town = 0..5\nprint(Town.cuts(\n");
    let snapshot = ws.snapshot();
    let api = snapshot.file(&cut_off).unwrap();
    assert!(!api.diagnostics(Depth::Full).unwrap().is_empty());
}

#[test]
fn a_variant_hovers_where_its_enum_declares_it() {
    let src = "enum Side = Left | Right | Off\nfn f(s: Side) -> Int = match s:\n    Side.Left => 1\n    _ => 0\nprint(f(Side.Off))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let title = |w: &str| {
        api.hover(src.find(w).unwrap() as u32)
            .unwrap()
            .unwrap()
            .title
    };
    assert_eq!(title("Left |"), "Side.Left");
    assert_eq!(title("Off\n"), "Side.Off");
    assert_eq!(title("Side ="), "enum Side = Left | Right | Off");
}

#[test]
fn a_bound_method_on_a_type_parameter_resolves() {
    let src = "fn flip<D: Index>(i: D) -> D = D.nth(D.count - 1 - i.ord)\ndomain V = 0..5\nprint(flip(V(1)))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let at = src.find("ord)").unwrap() as u32;
    assert!(api.name_at(at).unwrap().is_some());
    let title = api.hover(at).unwrap().unwrap().title;
    assert!(title.contains("ord"), "{title}");
    let lit = api.highlights().unwrap();
    assert!(lit.iter().any(|h| h.range.start == at), "{lit:?}");
}

#[test]
fn a_struct_const_resolves_where_it_is_read() {
    let src = "use std.grid.{Dir4}\nlet d = Dir4.up\nprint(d.delta)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let at = src.find("up\n").unwrap() as u32;
    let title = api.hover(at).unwrap().unwrap().title;
    assert!(title.contains("up"), "{title}");
}

#[test]
fn a_struct_const_is_its_own_declaration() {
    let src = "struct P(x: Int):\n    const zero: P = P(0)\nlet p = P.zero\nprint(p.x)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let read = src.find("zero\n").unwrap() as u32;
    assert_eq!(
        api.hover(read).unwrap().unwrap().title,
        "const zero: P = P(0)"
    );
    let decl = src.find("zero:").unwrap() as u32;
    let (_, key) = api.name_at(read).unwrap().unwrap();
    let uses = api.uses(&key).unwrap();
    let at: Vec<u32> = uses.iter().map(|u| u.range.start).collect();
    assert!(at.contains(&decl) && at.contains(&read), "{at:?}");
    assert!(!at.contains(&(src.find("P(x").unwrap() as u32)), "{at:?}");
}

#[test]
fn an_optional_pattern_names_the_fn_it_matches_through() {
    let src =
        "fn f(o: ?Int) -> Int = match o:\n    Some(v) => v\n    None => 0\nprint(f(Some(3)))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let decl = |at: usize| api.name_at(at as u32).unwrap().unwrap().1;
    assert_eq!(
        decl(src.find("Some(v)").unwrap()),
        decl(src.find("Some(3)").unwrap())
    );
}

#[test]
fn a_use_line_names_its_modules() {
    let src = "use std.marks.{Interner}\nfn ids(t: Interner<Str>) -> Int = t.len()\nprint(ids(Interner<Str>()))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let marks = src.find("marks").unwrap() as u32;
    let (_, decl) = api.name_at(marks).unwrap().unwrap();
    assert_eq!(
        decl.key,
        cpl_driver::host::DeclKey::Module("std.marks".into())
    );
    assert!(decl.std);
    assert_eq!(
        decl.at.as_ref().map(|(f, _)| f.path().to_string()),
        Some("std/marks.cp".into())
    );
    let hover = api.hover(marks).unwrap().unwrap();
    assert_eq!(hover.title, "mod std.marks");
    assert!(hover.docs.is_some_and(|d| !d.is_empty()));
    let lit = api.highlights().unwrap();
    let kind = lit.iter().find(|h| h.range.start == marks).map(|h| h.kind);
    assert_eq!(kind, Some(crate::TokenKind::Namespace), "{lit:?}");
    assert!(matches!(
        api.rename(&decl, "tags").unwrap(),
        Err(super::RenameError::NotInWorkspace)
    ));
}

#[test]
fn a_blocks_domain_is_a_declaration_with_uses() {
    let src = "let n = 3\nfor _ in 0..2:\n    domain Node = 0..n\n    fn up(v: Node) -> Node = v\n    let xs: [Node]Int = 0\n    print(xs[up(Node.first!)])\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let at = |s: &str| src.find(s).unwrap() as u32;
    let (_, decl) = api.name_at(at("Node =")).unwrap().unwrap();
    assert!(
        matches!(decl.key, cpl_driver::host::DeclKey::Domain { .. }),
        "{:?}",
        decl.key
    );
    for used in [
        at("v: Node") + 3,
        at("-> Node") + 3,
        at("[Node]") + 1,
        at("Node.first"),
    ] {
        let (_, named) = api.name_at(used).unwrap().unwrap();
        assert_eq!(named.key, decl.key, "at {used}");
    }
    let hover = api.hover(at("[Node]") + 1).unwrap().unwrap();
    assert_eq!(hover.title, "domain Node = 0..n");
    let lit = api.highlights().unwrap();
    let kind = lit
        .iter()
        .find(|h| h.range.start == at("Node ="))
        .map(|h| h.kind);
    assert_eq!(kind, Some(crate::TokenKind::Domain), "{lit:?}");
}

/// `std` of a use line is the library root, not a module (R11.2.1): its own key, hovered as
/// `lib std`, colored as a namespace, with no text to open and no rename.
#[test]
fn a_use_line_names_its_library_root() {
    let src = "use std.marks.{Interner}\nfn ids(t: Interner<Str>) -> Int = t.len()\nprint(ids(Interner<Str>()))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let (range, decl) = api.name_at(4).unwrap().unwrap();
    assert_eq!(&src[range.start as usize..range.end as usize], "std");
    assert_eq!(decl.key, cpl_driver::host::DeclKey::Root("std".into()));
    assert!(decl.std);
    assert_eq!(decl.at, None);
    let hover = api.hover(4).unwrap().unwrap();
    assert_eq!(hover.title, "lib std");
    assert!(hover.docs.is_some_and(|d| !d.is_empty()));
    let lit = api.highlights().unwrap();
    let kind = lit.iter().find(|h| h.range.start == 4).map(|h| h.kind);
    assert_eq!(kind, Some(crate::TokenKind::Namespace), "{lit:?}");
    assert!(matches!(
        api.rename(&decl, "core").unwrap(),
        Err(super::RenameError::NotInWorkspace)
    ));
}

#[test]
fn a_fn_names_itself_where_it_recurs() {
    let src = "let n = 5\n@memo(array)\nfn win(k: 0..=n) -> Int =\n    if k == 0: 1\n    else: win(k - 1) * 2\nprint(win(n))\nfor _ in 0..1:\n    fn walk(k: Int) -> Int = if k == 0: 0 else: walk(k - 1)\n    print(walk(2))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let at = |s: &str| src.find(s).unwrap() as u32;
    for (declared, uses) in [
        ("win(k:", ["win(k -", "win(n"]),
        ("walk(k:", ["walk(k -", "walk(2"]),
    ] {
        let (_, decl) = api.name_at(at(declared)).unwrap().unwrap();
        for used in uses {
            let (_, named) = api.name_at(at(used)).unwrap().unwrap();
            assert_eq!(named.key, decl.key, "{used}");
        }
    }
    let hover = api.hover(at("win(n")).unwrap().unwrap();
    assert_eq!(hover.title, "fn win(k: 0..=n) -> Int");
    let lit = api.highlights().unwrap();
    let kind = lit
        .iter()
        .find(|h| h.range.start == at("win(k -"))
        .map(|h| h.kind);
    assert_eq!(kind, Some(crate::TokenKind::Function), "{lit:?}");
}

/// `memo` of `@memo(array)` is a decorator of the language's closed set (R06.4), hovered with
/// what it does and colored as one; `array` is the `@memo_table(array)` struct (R06.4.1).
#[test]
fn a_memo_decorator_names_itself_and_its_table() {
    let src = "@memo(array)\nfn ways(i: 0..=5) -> Int = if i < 2: 1 else: ways(i - 1) + ways(i - 2)\nprint(ways(5))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let memo = src.find("memo").unwrap() as u32;
    let (_, decl) = api.name_at(memo).unwrap().unwrap();
    assert_eq!(
        decl.key,
        cpl_driver::host::DeclKey::Decorator("memo".into())
    );
    let hover = api.hover(memo).unwrap().unwrap();
    assert_eq!(hover.title, "@memo");
    assert!(hover.docs.is_some_and(|d| d.contains("R06.4.1")));
    let lit = api.highlights().unwrap();
    let kind = |at: u32| lit.iter().find(|h| h.range.start == at).map(|h| h.kind);
    assert_eq!(kind(memo), Some(crate::TokenKind::Decorator), "{lit:?}");
    assert!(matches!(
        api.rename(&decl, "cache").unwrap(),
        Err(super::RenameError::NotInWorkspace)
    ));
    let array = src.find("array").unwrap() as u32;
    let (_, table) = api.name_at(array).unwrap().unwrap();
    assert!(
        matches!(&table.key, cpl_driver::host::DeclKey::Item(p) if p.module.starts_with("std.")),
        "{:?}",
        table.key
    );
    assert!(table.std);
    assert_eq!(kind(array), Some(crate::TokenKind::Type), "{lit:?}");
    assert!(api.hover(array).unwrap().is_some());
}

/// `t.Pre` written as a type names the binding `t` and the domain it owns (R02.9.3): `Pre` is
/// keyed by its owner, hovered as `domain t.Pre`, colored as a domain, and goes to `t`.
#[test]
fn an_owned_domain_path_names_its_owner_and_domain() {
    let src = "domain V = 0..3\nlet tree = Rooted(Graph.undirected([(u: V.nth(0), v: V.nth(1)), (u: V.nth(1), v: V.nth(2))]), V.first!)\nlet p: tree.Pre = tree.pos(V.first!)\nprint(p.ord)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let binder = src.find("tree =").unwrap() as u32;
    let (_, owner) = api.name_at(binder).unwrap().unwrap();
    let head = src.find("tree.Pre").unwrap() as u32;
    let (_, named) = api.name_at(head).unwrap().unwrap();
    assert_eq!(named.key, owner.key);
    let pre = head + "tree.".len() as u32;
    let (_, decl) = api.name_at(pre).unwrap().unwrap();
    assert_eq!(
        decl.key,
        cpl_driver::host::DeclKey::Owned {
            owner: Box::new(owner.key.clone()),
            path: "Pre".into()
        }
    );
    assert_eq!(decl.at.as_ref().map(|(_, s)| s.start), Some(binder));
    assert_eq!(api.hover(pre).unwrap().unwrap().title, "domain tree.Pre");
    let lit = api.highlights().unwrap();
    let kind = lit.iter().find(|h| h.range.start == pre).map(|h| h.kind);
    assert_eq!(kind, Some(crate::TokenKind::Domain), "{lit:?}");
}

/// A payload's field is declared by its variant and named by the label a construction writes;
/// a bare variant the expected enum gives is that variant (R02.7.1).
#[test]
fn a_payload_field_and_an_expected_variant_resolve() {
    let src = "enum Exit:\n    Origin\n    Trigger(i: Int)\nvar xs: [0..2]Exit = Trigger(i: 0)\nfor k in 0..2:\n    xs[k] = if k < 1: Trigger(k) else: Origin\nprint(0)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let field = src.find("i: Int").unwrap() as u32;
    let (_, decl) = api.name_at(field).unwrap().unwrap();
    assert!(matches!(&decl.key, cpl_driver::host::DeclKey::Field { name, .. } if name == "i"));
    let label = src.find("i: 0").unwrap() as u32;
    assert_eq!(api.name_at(label).unwrap().unwrap().1.key, decl.key);
    let origin = src.rfind("Origin").unwrap() as u32;
    let (_, v) = api.name_at(origin).unwrap().unwrap();
    assert!(matches!(&v.key, cpl_driver::host::DeclKey::Variant { name, .. } if name == "Origin"));
}

/// `Z.zero` names alias `Z`; `with io(answers: ..)` names context `io` and its field
/// `answers` (R09.1).
#[test]
fn an_alias_head_and_a_with_context_resolve() {
    let src = "type Z = Mod<1_000_000_007>\nwith io(answers: (\"Yes\", \"No\"))\nprint(Z.zero)\nprint(yes(true))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    let at = |s: &str| src.find(s).unwrap() as u32;
    let (_, z) = api.name_at(at("Z.zero")).unwrap().unwrap();
    let (_, z_decl) = api.name_at(at("Z =")).unwrap().unwrap();
    assert_eq!(z.key, z_decl.key);
    let (_, io) = api.name_at(at("io(")).unwrap().unwrap();
    assert!(
        matches!(&io.key, cpl_driver::host::DeclKey::Item(p) if &*p.name == "io"),
        "{:?}",
        io.key
    );
    assert!(io.std);
    let (_, answers) = api.name_at(at("answers")).unwrap().unwrap();
    assert!(
        matches!(&answers.key, cpl_driver::host::DeclKey::CtxField { name, .. } if name == "answers"),
        "{:?}",
        answers.key
    );
    assert!(api.hover(at("io(")).unwrap().is_some());
    assert!(api.hover(at("answers")).unwrap().is_some());
    let lit = api.highlights().unwrap();
    let kind = |s: &str| lit.iter().find(|h| h.range.start == at(s)).map(|h| h.kind);
    assert_eq!(kind("io("), Some(crate::TokenKind::Variable), "{lit:?}");
    assert_eq!(kind("answers"), Some(crate::TokenKind::Property), "{lit:?}");
}

#[test]
fn a_top_level_domain_hovers_by_its_ends_not_its_key() {
    let mut ws = workspace();
    let text = "let m = 3\nlet wires: [m]Int = [1, 2, 3]\nprint(wires[0])\n";
    let f = set(&mut ws, text);
    let s = ws.snapshot();
    let at = text.rfind("wires").unwrap() as u32;
    let hover = s.file(&f).unwrap().hover(at).unwrap().expect("a hover");
    let shown = format!("{hover:?}");
    assert!(!shown.contains('@') && !shown.contains('#'), "{shown}");
    assert!(shown.contains("[0..m]Int"), "{shown}");
}

/// A fn passed by name where a fn value is wanted hovers and highlights as that fn, as its call
/// would: the lambda forwarding to a fn with a rest parameter is not written.
#[test]
fn a_fn_passed_as_a_value_hovers_as_that_fn() {
    let mut ws = workspace();
    let text = "let m = Monoid<?Int>(None, min)\nprint(m.id)\n";
    let f = set(&mut ws, text);
    let s = ws.snapshot();
    let api = s.file(&f).unwrap();
    let at = text.find("min").unwrap() as u32;
    let hover = api.hover(at).unwrap().expect("a hover");
    assert!(format!("{hover:?}").contains("fn min"), "{hover:?}");
    let lit = api.highlights().unwrap();
    let kind = lit.iter().find(|h| h.range.start == at).map(|h| h.kind);
    assert_eq!(kind, Some(crate::TokenKind::Function), "{lit:?}");
}

/// A `use` line cut short resolves as far as it goes, its root included, and never panics: a
/// path of one word has no module after its root to look for (recovery mutants).
#[test]
fn a_use_line_cut_short_resolves_its_root() {
    for src in [
        "use std\nprint(1)\n",
        "use std.\nprint(1)\n",
        "use std.mar\nprint(1)\n",
    ] {
        let mut ws = workspace();
        let file = set(&mut ws, src);
        let snapshot = ws.snapshot();
        let api = snapshot.file(&file).unwrap();
        let (_, decl) = api.name_at(4).unwrap().unwrap();
        assert_eq!(
            decl.key,
            cpl_driver::host::DeclKey::Root("std".into()),
            "{src:?}"
        );
        api.highlights().unwrap();
    }
}

/// `= v` with no place before the `=` assigns nothing, but its value is still checked, so the
/// names in it resolve (3eadf254f; the parser half is `an_assignment_with_no_place_has_no_target`).
#[test]
fn a_value_assigned_to_no_place_still_resolves() {
    let src = "fn f(a: Int):\n    =a\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    api.highlights().unwrap();
    let (_, decl) = api
        .name_at(src.rfind('a').unwrap() as u32)
        .unwrap()
        .unwrap();
    assert!(
        matches!(decl.key, cpl_driver::host::DeclKey::Param { .. }),
        "{:?}",
        decl.key
    );
}

#[test]
fn a_member_hole_before_damage_in_a_header_is_one_fact() {
    // `..=` with a `.` deleted: the header ends at `a.`, and `=a:` is damage on its line, so
    // the zero-width spot after the `.` is the member hole alone; the body still resolves.
    let src = "fn f(a: Int) -> Int:\n    var s = 0\n    for i in a.=a:\n        s += i\n    s\nprint(f(1))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    api.highlights().unwrap();
    let at = src.find("s += i").unwrap() as u32;
    let (_, decl) = api.name_at(at).unwrap().unwrap();
    assert!(
        matches!(decl.key, cpl_driver::host::DeclKey::Local { .. }),
        "{:?}",
        decl.key
    );
}

/// A fn named where a fn of fewer parameters is wanted is called through a lambda the checker
/// makes, its rest defaulted or variadic (R06.1.5, R06.1.8): the written name still resolves
/// to the fn, as `min` does in `Monoid<Int>(0, min)`.
#[test]
fn a_fn_passed_as_a_shorter_fn_names_its_item() {
    for (src, module, name) in [
        (
            "let m = Monoid<Int>(0, min)\nprint(m.id)\n",
            "std.ops",
            "min",
        ),
        (
            "let m: (Int, Int) -> Int = max\nprint(m(1, 2))\n",
            "std.ops",
            "max",
        ),
        (
            "fn bump(x: Int, by: Int = 1) -> Int = x + by\nprint([1, 2].map(bump))\n",
            "program",
            "bump",
        ),
    ] {
        let mut ws = workspace();
        let file = set(&mut ws, src);
        let snapshot = ws.snapshot();
        let api = snapshot.file(&file).unwrap();
        let (_, decl) = api
            .name_at(src.rfind(name).unwrap() as u32)
            .unwrap()
            .unwrap();
        let cpl_driver::host::DeclKey::Item(item) = &decl.key else {
            panic!("{src:?}: {:?}", decl.key);
        };
        assert_eq!((&*item.module, &*item.name), (module, name), "{src:?}");
        api.highlights().unwrap();
    }
}

/// `if b.() == []: return true`, a name cut from a method call: the `(` it leaves is damage
/// inside `b.`, and the body the header lacks is a `Missing` place where that damage ends. The
/// member hole is right after the `.`, so each spot has one fact (recovery mutants).
#[test]
fn a_member_hole_before_damage_is_right_after_its_dot() {
    let src =
        "fn f(b: List<Int>) -> Bool:\n    if b.() == []: return true\n    false\nprint(f([]))\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    api.highlights().unwrap();
    let dot = src.find("b.").unwrap() as u32 + 2;
    let offered = api.complete(dot).unwrap();
    assert!(
        offered.items.iter().any(|c| c.label == "len"),
        "{offered:?}"
    );
}

/// `if c: xs.,push(1)`, a stray `,` after a one-line body's `xs.`: the rest of the line is
/// damage, not a statement whose missing value sits on the member hole (recovery mutants).
#[test]
fn what_a_one_line_body_leaves_on_its_line_is_no_statement() {
    let src = "fn f(xs: List<Int>):\n    if true: xs.,push(1)\nf([])\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    api.highlights().unwrap();
    let dot = src.find("xs.").unwrap() as u32 + 3;
    let offered = api.complete(dot).unwrap();
    assert!(
        offered.items.iter().any(|c| c.label == "push"),
        "{offered:?}"
    );
}

/// `= a` with no place before its `=`: the value still checks, so its names resolve.
#[test]
fn an_assignment_with_no_place_resolves_its_value() {
    let src = "fn f(a: Int):\n    =a\nf(1)\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    api.highlights().unwrap();
    let (_, decl) = api
        .name_at(src.find("=a").unwrap() as u32 + 1)
        .unwrap()
        .unwrap();
    assert!(
        matches!(decl.key, cpl_driver::host::DeclKey::Param { .. }),
        "{:?}",
        decl.key
    );
}

/// A context field's type is written in the context's declaration: each read of `opt.k` in a
/// `uses` fn names nothing in that fn, so the facts hold no token twice (resolution.md R1).
#[test]
fn a_context_fields_type_is_named_by_its_declaration_alone() {
    let src = "context opt:\n    k: Int = 2\nfn both() uses opt = print(opt.k, opt.k)\nwith opt(k: 7):\n    both()\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let api = snapshot.file(&file).unwrap();
    // The facts assert each token resolves once; before, both reads named the `Int` (20..23).
    api.highlights().unwrap();
}

#[test]
fn completion_offers_a_std_name_outside_the_view_with_its_use_line() {
    let src = "domain V = 0..3\nlet g: [V]List<V> = [[1], [0, 2], [1]]\nprint(odd_cy\n";
    let mut ws = workspace();
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let at = (src.find("odd_cy").unwrap() + "odd_cy".len()) as u32;
    let got = snapshot.file(&file).unwrap().complete(at).unwrap();
    let item = (got.items.iter()).find(|c| c.label == "odd_cycle");
    let item = item.unwrap_or_else(|| panic!("no odd_cycle in {:?}", got.items.first()));
    assert_eq!(item.detail, "use std.graph.odd_cycle");
    let [(span, text)] = &item.edits[..] else {
        panic!("{:?}", item.edits)
    };
    assert_eq!(
        (span.start, text.as_str()),
        (0, "use std.graph.odd_cycle\n")
    );
}

#[test]
fn declaration_keywords_complete_only_a_statement_prefix() {
    use crate::CompletionKind;
    let mut ws = workspace();
    for (src, expected) in [
        ("str", Some("struct")),
        ("fn f():\n    str", Some("struct")),
        ("let a = 1\ndom", Some("domain")),
        ("im", Some("impl")),
        ("trai", Some("trait")),
        ("s", None),
        ("Str", None),
        ("let a = str", None),
        ("let a: str", None),
        ("let a = 1\na.str", None),
        ("print(\n    str", None),
        ("// str", None),
        ("\"str", None),
        ("struct Point:\n    str", None),
        ("let str = 1\nstr", Some("str")),
    ] {
        let file = set(&mut ws, src);
        let snapshot = ws.snapshot();
        let api = snapshot.file(&file).unwrap();
        let items = api.complete(src.len() as u32).unwrap().items;
        let keywords: Vec<_> = items
            .iter()
            .filter(|c| c.kind == CompletionKind::Keyword)
            .map(|c| c.label.as_str())
            .collect();
        if let Some(first) = expected {
            assert_eq!(
                items.first().map(|c| c.label.as_str()),
                Some(first),
                "{src}"
            );
            assert_eq!(items[0].insert.1, first);
            assert_eq!(items[0].call_empty, None);
            assert!(items[0].edits.is_empty());
            assert_eq!(keywords, [if first == "str" { "struct" } else { first }]);
        } else {
            assert!(keywords.is_empty(), "{src}: {keywords:?}");
        }
    }
}

#[test]
fn completion_distinguishes_primitive_types_from_values() {
    let mut ws = workspace();
    for (src, expected) in [
        ("let x = Int.", true),
        ("let x = Int.MA", true),
        ("type Count = Int\nlet x = Count.MA", true),
        ("type Count = Int\nlet x = Count.", true),
        ("let x = Char.M", true),
        ("type Letter = Char\nlet x = Letter.M", true),
        ("let c = 'a'\nlet x = c.M", false),
        ("let x = Bool.", true),
        ("let x = F64.", false),
        ("let i = 1\nlet x = i.", false),
        ("fn f(Int: Int) = Int.MA", false),
        ("fn f(Int: Int) = Int.", false),
        ("fn f<Int>(x: Int) = Int.", false),
    ] {
        let file = set(&mut ws, src);
        let snapshot = ws.snapshot();
        let api = snapshot.file(&file).unwrap();
        let items = api.complete(src.len() as u32).unwrap().items;
        let max = items.iter().find(|c| c.label == "MAX");
        assert_eq!(max.is_some(), expected, "{src}");
        if let Some(c) = max {
            assert_eq!(c.call_empty, None);
            assert_eq!(c.insert.1, "MAX");
            assert_eq!(c.insert.0.start as usize, src.rfind('.').unwrap() + 1);
            assert!(!items.iter().any(|c| c.label == "abs"));
        }
    }
}

#[test]
fn completion_offers_member_types_on_domains_only() {
    let mut ws = workspace();
    for (src, expected) in [
        ("domain I = 0..5\nlet x = I.", true),
        ("domain I = 0..5\nlet x = I.cu", true),
        ("domain I = 0..5\nlet x: [I.cu", true),
        ("domain I = 0..5\nlet x: [I.", true),
        ("domain I = 0..5\nlet x: I.cu", true),
        ("fn f():\n    domain I = 0..5\n    let x = I.cu", true),
        ("domain I = 0..5\nlet r = I\nlet x = r.cu", false),
        ("let r = 0..5\nlet x = r.", false),
        ("domain I = 0..5\nfn f(I: Int) = I.cu", false),
        ("domain I = 0..5\nfn f<I>(x: I.cu", false),
        ("domain I = 0..5\nlet x = 1 // I.cu", false),
        ("domain I = 0..5\nlet x: [Other.I.cu", false),
    ] {
        let file = set(&mut ws, src);
        let snapshot = ws.snapshot();
        let api = snapshot.file(&file).unwrap();
        let items = api.complete(src.len() as u32).unwrap().items;
        let cuts = items.iter().find(|c| c.label == "cuts");
        assert_eq!(cuts.is_some(), expected, "{src}");
        if let Some(c) = cuts {
            assert_eq!(c.call_empty, None);
            assert_eq!(c.insert.0.start as usize, src.rfind('.').unwrap() + 1);
            assert_eq!(items[0].label, "cuts");
            assert!(c.docs.is_some());
            if src.ends_with('.') {
                assert!(items.iter().any(|c| c.label == "subsets"));
                assert!(items.iter().any(|c| c.label == "ranges"));
                assert_eq!(items.iter().any(|c| c.label == "len"), !src.contains('['));
            }
        }
    }
}

#[test]
fn type_completion_imports_a_type_unless_a_generic_hides_it() {
    let mut ws = workspace();
    for (src, imported) in [("let x: Kmp", true), ("fn f<KmpAutomaton>(x: Kmp", false)] {
        let file = set(&mut ws, src);
        let snapshot = ws.snapshot();
        let got = snapshot
            .file(&file)
            .unwrap()
            .complete(src.len() as u32)
            .unwrap();
        let mut matches = got.items.iter().filter(|c| c.label == "KmpAutomaton");
        let item = matches.next().expect("KmpAutomaton");
        assert!(matches.next().is_none());
        if imported {
            assert_eq!(item.edits[0].1, "use std.strings.KmpAutomaton\n");
        } else {
            assert!(item.edits.is_empty());
        }
    }
}

#[test]
fn completion_imports_traits_only_in_trait_positions() {
    let mut ws = workspace();
    let mut folds = |src: &str| {
        let file = set(&mut ws, src);
        let snapshot = ws.snapshot();
        let at = src.trim_end().len() as u32;
        let got = snapshot.file(&file).unwrap().complete(at).unwrap();
        got.items
            .into_iter()
            .filter(|c| c.label == "Folds")
            .collect::<Vec<_>>()
    };
    for src in ["impl Fold\n", "fn f<T: Fo\n", "impl Folds\n"] {
        let items = folds(src);
        let [item] = items.as_slice() else {
            panic!("{src}: {items:?}")
        };
        assert_eq!(item.insert.1, "Folds");
        assert_eq!(item.edits.len(), 1);
        assert_eq!(item.edits[0].1, "use std.algebra.Folds\n");
    }
    let visible = folds("use std.algebra.Folds\nimpl Fold\n");
    assert_eq!(visible.len(), 1);
    assert!(visible[0].edits.is_empty());
    for src in ["impl F\n", "let x: Fold\n", "let x = Fold\n"] {
        assert!(folds(src).is_empty(), "{src}");
    }
}

#[test]
fn completion_offers_ours_for_the_name_another_library_uses() {
    let mut ws = workspace();
    let mut complete = |src: &str, typed: &str| {
        let file = set(&mut ws, src);
        let snapshot = ws.snapshot();
        let at = (src.find(typed).unwrap() + typed.len()) as u32;
        snapshot.file(&file).unwrap().complete(at).unwrap().items
    };
    let mut found = |src: &str, typed: &str, label: &str| {
        let item = complete(src, typed).into_iter().find(|c| c.label == label);
        item.unwrap_or_else(|| panic!("`{typed}` offers no `{label}`"))
    };
    let said = |c: &crate::Completion| c.alias.as_ref().map(|f| (f.lib, f.name.clone()));
    let lower = found("let xs = [1, 2, 3]\nprint(lower_b\n", "lower_b", "first_ge");
    assert_eq!(said(&lower), Some(("C++", "lower_bound".into())));
    assert_eq!(lower.insert.1, "first_ge", "ours is what it writes");
    // A name an import brings says what it is as a name in view does.
    assert!(lower.gives.is_some(), "{:?}", lower.head);
    assert!(lower
        .card
        .is_some_and(|c| c.facts.iter().any(|f| f.label == "cost")));
    let bisect = found(
        "let xs = [1, 2, 3]\nprint(bisect_l\n",
        "bisect_l",
        "first_ge",
    );
    assert_eq!(said(&bisect), Some(("Python", "bisect_left".into())));
    let list = found("let xs: ArrayL\n", "ArrayL", "List");
    assert_eq!(said(&list), Some(("Java", "ArrayList".into())));
    let heap = found("let h = PriorityQ\n", "PriorityQ", "Heap");
    assert_eq!(said(&heap), Some(("Java", "PriorityQueue".into())));
    // A member answers to its foreign name too.
    let member = found("let xs = [1]\nprint(xs.lower_b)\n", "lower_b", "first_ge");
    assert_eq!(said(&member), Some(("C++", "lower_bound".into())));
    let push = found("var xs = [1]\nxs.push_b\n", "push_b", "push");
    assert_eq!(said(&push), Some(("C++", "push_back".into())));
    let len = found("let xs = [1]\nprint(xs.siz)\n", "siz", "len");
    assert_eq!(said(&len), Some(("C++", "size".into())));
    let app = found("var xs = [1]\nxs.appe\n", "appe", "push");
    assert_eq!(said(&app), Some(("Python", "append".into())));
    let min = found("let xs = [1]\nprint(xs.min_el)\n", "min_el", "min");
    assert_eq!(said(&min), Some(("C++", "min_element".into())));
    // Its own name says nothing of another library's.
    assert_eq!(said(&found("print(first_g\n", "first_g", "first_ge")), None);
    // `it` starts `itertools.chain` and means no `chain`; `Po` is not `Mod` for `pow` over it.
    let mut none = |src: &str, typed: &str| {
        let aliased = complete(src, typed).into_iter().find(|c| c.alias.is_some());
        assert_eq!(aliased.map(|c| c.label), None, "{typed}");
    };
    none("print(it\n", "it");
    none("let m: Po\n", "Po");
    none("print(push_b\n", "push_b");
    none("var h = Heap<Int>()\nh.push_b\n", "push_b");
    none("print(min_el\n", "min_el");
}

/// Rtrace.4: a judge build has asserts off, so `debug(x)` there is `x` and writes nothing.
#[test]
fn a_judge_build_drops_debug_lines() {
    let mut ws = workspace();
    let f = set(&mut ws, "let x = 3\ndebug(x, 1)\nprint(debug(x) + 1)\n");
    let s = ws.snapshot();
    let generic = crate::judge_of("print(1)\n").unwrap();
    let judge = s.emit_cpp(&f, &generic).unwrap().unwrap().text;
    let checked = s.program(&f).unwrap().unwrap().program.cpp().unwrap();
    // The compiler supplies this label, so it cannot match the source header.
    let label = "[line ";
    assert!(
        checked.contains(label),
        "a checked build writes the debug line"
    );
    assert!(!judge.contains(label), "a judge build writes no debug line");

    // Check both streams too. A label alone cannot tell us if the trace runs,
    // or if removing it changes the value of the expression.
    for (mode, cpp, trace) in [
        ("checked", checked, "[line 2] x, 1 = 3, 1\n[line 3] x = 3\n"),
        ("judge", judge, ""),
    ] {
        let flags = ["-std=c++17", "-w", "-pthread"];
        let (bin, _) = cpl_cases::run::cxx::build(cpp.as_bytes(), &flags).expect("g++ builds it");
        let ran = std::process::Command::new(bin).output().expect("runs");
        assert!(ran.status.success(), "{mode}: {ran:?}");
        assert_eq!(String::from_utf8(ran.stdout).unwrap(), "4\n", "{mode}");
        assert_eq!(String::from_utf8(ran.stderr).unwrap(), trace, "{mode}");
    }
}

#[test]
fn a_context_copy_keeps_the_setting_site_of_this_program() {
    fn emit(ws: &mut Workspace, path: &str, src: &str) -> String {
        let file = FileId::new(path);
        ws.apply(vec![Change::SetText {
            file: file.clone(),
            text: src.into(),
        }]);
        let profile = crate::judge_of(src).unwrap();
        ws.snapshot()
            .emit_cpp(&file, &profile)
            .unwrap()
            .unwrap()
            .text
    }

    let src = "with io(answers: (\"yes\", \"no\"))\nprint(yes(read<Int>() == 0))\n";
    let second = format!("// a different root\n\n{src}");
    let cold = emit(&mut workspace(), "second.cp", &second);
    let mut ws = workspace();
    emit(&mut ws, "first.cp", src);
    let warm = emit(&mut ws, "second.cp", &second);
    assert!(
        cold == warm,
        "a previous root changed the emitted source lines"
    );
}

#[test]
fn array_input_keeps_declarations_on_their_side_of_a_branch() {
    // Range input binds a temporary in one arm, then another of the same
    // type after the branch. Joining those declarations hides the latter.
    let mut ws = workspace();
    let source = "let a = read<[2]1..=3>()\nprint(a[0], a[1])\n";
    let f = set(&mut ws, source);
    let s = ws.snapshot();
    let judge = s
        .emit_cpp(&f, &crate::judge_of(source).unwrap())
        .unwrap()
        .unwrap();
    for cpp in [
        s.program(&f).unwrap().unwrap().program.cpp().unwrap(),
        judge.text,
    ] {
        let flags = ["-std=c++17", "-w", "-pthread"];
        let (bin, _) = cpl_cases::run::cxx::build(cpp.as_bytes(), &flags).expect("g++ builds it");
        let ran = cpl_cases::run::run_within(
            std::process::Command::new(bin),
            b"1 3\n",
            std::time::Duration::from_secs(5),
        );
        assert_eq!(ran.status, Some(0), "{}", ran.stderr);
        assert_eq!(ran.stdout, "1 3\n");
    }
}

#[test]
fn a_tight_judge_limit_drops_inline_hints_before_refusing_the_file() {
    let mut ws = workspace();
    let source = "fn twice(x: Int) -> Int = x + x\nprint(twice(read<Int>()))\n";
    let f = set(&mut ws, source);
    let snapshot = ws.snapshot();
    let mut profile = crate::judge_of(source).unwrap();
    let build = |profile: &crate::JudgeProfile| snapshot.emit_cpp(&f, profile).unwrap().unwrap();
    let fast = build(&profile);
    profile.source_limit = fast.text.len();
    assert_eq!(build(&profile).text, fast.text);

    profile.source_limit -= 1;
    let small = build(&profile);
    assert!(small.text.contains(source));
    assert!(small.text.len() <= small.limit);

    profile.source_limit = small.text.len() - 1;
    let over = build(&profile);
    assert_eq!(over.text, small.text);
    assert_eq!(over.fit(), crate::Fit::Over);
}

#[test]
fn inline_hints_yield_to_headroom_without_lowering_the_submission_limit() {
    let mut ws = workspace();
    let program = "fn twice(x: Int) -> Int = x + x\nprint(twice(read<Int>()))\n";
    let profile = crate::judge_of(program).unwrap();
    let mut build = |source: &str| {
        let file = set(&mut ws, source);
        ws.snapshot().emit_cpp(&file, &profile).unwrap().unwrap()
    };
    let fast = build(program);
    // One byte over the hint budget, still well within the judge's limit.
    let padding = profile.aim() + 1 - fast.text.len();
    let source = format!("{program}//{}\n", "x".repeat(padding - 3));
    let small = build(&source);
    assert!(small.text.contains(&source));
    assert!(small.text.len() <= profile.aim());
    assert_eq!(small.limit, profile.limit());
    assert_eq!(small.fit(), crate::Fit::Warn);
}

#[test]
fn a_judge_build_is_not_the_checked_build_and_prints_the_same_bytes_each_time() {
    let mut ws = workspace();
    let f = set(&mut ws, "let n: Int = read()\nprint(10 / n)\n");
    let s = ws.snapshot();
    let generic = crate::judge_of("print(1)\n").unwrap();
    let judge = s.emit_cpp(&f, &generic).unwrap().unwrap();
    let checked = s.program(&f).unwrap().unwrap().program.cpp().unwrap();
    assert_ne!(
        judge.text, checked,
        "a judge build is not the checked build"
    );
    let again = ws.snapshot().emit_cpp(&f, &generic).unwrap().unwrap();
    assert_eq!(
        judge.text, again.text,
        "the same program prints the same C++"
    );
    assert_eq!(judge.limit, 32 * 1024);
    assert_eq!(
        crate::judge_of("// judge: nowhere\n").err().unwrap(),
        "no judge is called `nowhere`"
    );
}

#[test]
fn lint_uses_the_binding_written_even_across_items() {
    let mut ws = workspace();
    let src = "let n = 1\nvar outer = 0\nfn f() -> Int:\n    var n = 10\n    outer += n\n    n\nvar xs = [1]\nxs.push(2)\nprint(f(), outer, xs)\n";
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let ds = snapshot.file(&file).unwrap().lint().unwrap();
    let codes: Vec<_> = ds.iter().map(|d| d.code.0).collect();
    assert_eq!(codes, ["L0201", "L0203"], "{ds:?}");
    assert_eq!(ds[0].span.start as usize, src.find("var n").unwrap());
}

#[test]
fn explicit_mut_arguments_and_projected_writes_need_var() {
    let mut ws = workspace();
    let src =
        "fn inc(mut a: Int): a += 1\nvar i = 1\ninc(mut i)\nvar a = [1]\na[0] = i\nprint(a)\n";
    let file = set(&mut ws, src);
    let ds = ws.snapshot().file(&file).unwrap().lint().unwrap();
    assert!(ds.is_empty(), "{ds:?}");
}

#[test]
fn header_lint_preserves_value_tests_and_optional_wildcards() {
    let mut ws = workspace();
    let src = "let x: ?Int = Some(2)\nlet present = x is Some(_)\nif x is Some(v) and v > 0:\n    print(v)\nif x is _:\n    print(yes(present))\n";
    let file = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let ds = snapshot.file(&file).unwrap().lint().unwrap();
    assert_eq!(
        ds.iter().map(|d| d.code.0).collect::<Vec<_>>(),
        ["L0207", "L0207"],
        "{ds:?}"
    );
    let (fixed, _) = snapshot.fixed(std::slice::from_ref(&file)).unwrap();
    assert_eq!(
        &**fixed.file(&file).unwrap().text(),
        src.replace("x is Some(v) and", "let Some(v) = x,")
    );
    assert!(fixed
        .file(&file)
        .unwrap()
        .diagnostics(Depth::Full)
        .unwrap()
        .is_empty());
}

#[test]
fn unused_values_follow_resolved_methods_and_scoped_levels() {
    let mut ws = workspace();
    let src = "struct A:
    @droppable fn id(self) -> Int = 1
struct B:
    fn id(self) -> Int = 2
fn use_b(x: B):
    x.id()
    with lint(discarded_result: allow):
        x.id()
    let _ = x.id()
A().id()
let _ = A().id()
use_b(B())
print(B().id())
";
    let f = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let file = snapshot.file(&f).unwrap();
    let diagnostics = file.diagnostics(Depth::Full).unwrap();
    let expected: Vec<_> = src
        .match_indices("x.id()")
        .step_by(2)
        .map(|(i, text)| Span::new(i as u32, (i + text.len()) as u32))
        .collect();
    assert_eq!(diagnostics.len(), expected.len(), "{diagnostics:?}");
    for (diag, span) in diagnostics.iter().zip(&expected) {
        assert_eq!(diag.code, cpl_diag::codes::UNUSED_VALUE);
        assert_eq!(diag.span, *span);
    }
    let lint = file.lint().unwrap();
    assert_eq!(
        lint.iter()
            .filter(|d| d.code == cpl_diag::lint::DISCARDED_RESULT.code)
            .map(|d| d.span)
            .collect::<Vec<_>>(),
        expected
    );
}

#[test]
fn repeated_walks_follow_bindings_and_ignore_materialized_lists() {
    let mut ws = workspace();
    let src = "fn walk(a: List<Int>):
    let c = a.filter(x => x > 0)
    let saved = c.collect()
    print(saved.sum(), saved.sum())
    if a.len > 1:
        print(c.sum())
    else:
        print(c.count())
    let d = a.map(x => x + 1)
    print(d.len, d.sum())
    with lint(chain_walked_twice: allow):
        print(d.sum())
    print(d.count())
walk([1, 2])
";
    let f = set(&mut ws, src);
    let snapshot = ws.snapshot();
    let file = snapshot.file(&f).unwrap();
    let errors = file.diagnostics(Depth::Full).unwrap();
    assert!(errors.is_empty(), "{errors:?}");
    let lint = file.lint().unwrap();
    assert_eq!(lint.len(), 1, "{lint:?}");
    assert_eq!(lint[0].code, cpl_diag::codes::CHAIN_WALKED_TWICE);
    assert_eq!(lint[0].span.start as usize, src.find("d.count()").unwrap());
}

#[test]
fn mutation_and_walk_lints_match_the_published_examples() {
    macro_rules! example {
        ($rule:literal, $name:literal) => {
            include_str!(concat!(
                "../../../../spec/checker-lints/",
                $rule,
                "/",
                $name,
                ".cp"
            ))
        };
    }
    macro_rules! examples {
        ($rule:literal, $code:expr) => {
            for (src, expected) in [
                (example!($rule, "before"), vec![$code]),
                (example!($rule, "after"), vec![]),
                (example!($rule, "near_miss"), vec![]),
            ] {
                let mut ws = workspace();
                let f = set(&mut ws, src);
                let snapshot = ws.snapshot();
                let lint = snapshot.file(&f).unwrap().lint().unwrap();
                assert_eq!(
                    lint.iter().map(|d| d.code).collect::<Vec<_>>(),
                    expected,
                    "{src}"
                );
                if let Some(d) = lint.first() {
                    let site = if d.code == cpl_diag::codes::SAME_PLACE_READ_WRITE {
                        "xs[0]"
                    } else {
                        "for x in"
                    };
                    assert!(d.span.start as usize >= src.rfind(site).unwrap());
                }
            }
        };
    }
    examples!(
        "same_place_read_write",
        cpl_diag::codes::SAME_PLACE_READ_WRITE
    );
    examples!("chain_walked_twice", cpl_diag::codes::CHAIN_WALKED_TWICE);
    examples!(
        "mut_generator_rewalked",
        cpl_diag::codes::MUT_GENERATOR_REWALKED
    );
}

#[test]
fn lazy_reads_warn_at_the_binding_only_when_work_repeats() {
    let src = "let a = [1, 2, 3]
let m = a.map(x => x + 1)
print(m[0], m[1])
for i in 0..3:
    print(m.len)
    let local = a.map(x => x + i)
    print(local.sum())
";
    for (text, count) in [
        (
            include_str!("../../../../spec/checker-lints/map_recomputed/before.cp"),
            1,
        ),
        (
            include_str!("../../../../spec/checker-lints/map_recomputed/after.cp"),
            0,
        ),
        (
            include_str!("../../../../spec/checker-lints/map_recomputed/near_miss.cp"),
            0,
        ),
        (src, 0),
    ] {
        let mut ws = workspace();
        let f = set(&mut ws, text);
        let snapshot = ws.snapshot();
        let file = snapshot.file(&f).unwrap();
        let lint = file.lint().unwrap();
        assert_eq!(lint.len(), count, "{text}: {lint:?}");
        if let Some(warning) = lint.first() {
            assert_eq!(warning.code, cpl_diag::codes::MAP_RECOMPUTED);
            assert_eq!(warning.span.start as usize, text.find("xs.map").unwrap());
        }
    }
}

#[test]
fn assignment_lint_respects_disjoint_indices() {
    for (case, expected) in [
        (
            include_str!("../../../../spec/conformance/core-05/take-into-other-index-loop.cp"),
            0,
        ),
        (
            include_str!("../../../../spec/conformance/core-05/take-into-other-index-guard.cp"),
            0,
        ),
        (
            include_str!("../../../../spec/conformance/core-05/take-into-other-index-may-alias.cp"),
            1,
        ),
        (
            include_str!(
                "../../../../spec/conformance/core-05/exercise-16-same-place-read-write-lint.cp"
            ),
            1,
        ),
        ("var xs = [[1], [2]]\nxs[0] = xs[1].take()\n", 0),
        ("var xs = [[1], [2]]\nxs[0] = xs[0].take()\n", 1),
    ] {
        let mut ws = workspace();
        let f = set(&mut ws, case);
        let snapshot = ws.snapshot();
        let findings = snapshot.file(&f).unwrap().lint().unwrap();
        assert_eq!(
            findings
                .iter()
                .filter(|d| d.code == cpl_diag::codes::SAME_PLACE_READ_WRITE)
                .count(),
            expected,
            "{case} {findings:?}"
        );
    }
}

#[test]
fn free_fold_uses_the_standard_declaration() {
    for (src, expected) in [
        (
            include_str!("../../../../spec/lints/free_fold/before.cp"),
            include_str!("../../../../spec/lints/free_fold/after.cp"),
        ),
        (
            "use std.seq.sort\nvar xs = [1, 2]\nsort(mut xs)\n",
            "use std.seq.sort\nvar xs = [1, 2]\nxs.sort()\n",
        ),
    ] {
        let mut ws = workspace();
        let f = set(&mut ws, src);
        let snapshot = ws.snapshot();
        let lint = snapshot.file(&f).unwrap().lint().unwrap();
        assert!(
            lint.iter()
                .all(|d| d.code == cpl_diag::lint::FREE_FOLD.code),
            "{lint:?}"
        );
        let (fixed, _) = snapshot.fixed(std::slice::from_ref(&f)).unwrap();
        assert_eq!(fixed.file(&f).unwrap().text().as_ref(), expected);
    }
    for src in [
        include_str!("../../../../spec/lints/free_fold/near_miss.cp"),
        include_str!("../../../../spec/lints/free_fold/after.cp"),
        "fn sum(xs: List<Int>) -> Int = xs.len\nprint(sum([1]))\n",
    ] {
        let mut ws = workspace();
        let f = set(&mut ws, src);
        let snapshot = ws.snapshot();
        let lint = snapshot.file(&f).unwrap().lint().unwrap();
        assert!(lint.is_empty(), "{lint:?}");
    }
}

#[test]
fn prelude_imports_only_remove_redundant_names_in_programs() {
    for (src, expected) in [
        (
            include_str!("../../../../spec/lints/redundant_prelude_import/before.cp"),
            include_str!("../../../../spec/lints/redundant_prelude_import/after.cp"),
        ),
        (
            "use std.graph.{Graph, arc_len, Tree}\nprint(1)\n",
            "use std.graph.{arc_len}\nprint(1)\n",
        ),
        ("use std.graph.Graph\r\nprint(1)\r\n", "print(1)\r\n"),
    ] {
        let mut ws = workspace();
        let f = set(&mut ws, src);
        let snapshot = ws.snapshot();
        let (fixed, _) = snapshot.fixed(std::slice::from_ref(&f)).unwrap();
        assert_eq!(fixed.file(&f).unwrap().text().as_ref(), expected);
    }
    for src in [
        include_str!("../../../../spec/lints/redundant_prelude_import/near_miss.cp"),
        "use std.graph.{Graph}\npub fn f() -> Int = 1\n",
        "use std.graph.*\nprint(1)\n",
        "use std.graph as gr\nprint(1)\n",
    ] {
        let mut ws = workspace();
        let f = set(&mut ws, src);
        let snapshot = ws.snapshot();
        let lint = snapshot.file(&f).unwrap().lint().unwrap();
        assert!(lint.is_empty(), "{src}: {lint:?}");
    }
}

#[test]
fn optional_guard_matches_the_unwrapped_binding() {
    for (src, count) in [
        (
            include_str!("../../../../spec/lints/none_check_unwrap/before.cp"),
            1,
        ),
        (
            include_str!("../../../../spec/lints/none_check_unwrap/after.cp"),
            0,
        ),
        (
            include_str!("../../../../spec/lints/none_check_unwrap/near_miss.cp"),
            0,
        ),
        (
            "fn f(a: ?Int, b: ?Int) -> Bool = a != None and b! == 1\n",
            0,
        ),
        ("fn f(a: ?Int) -> Bool = None != a and a! == 1\n", 1),
    ] {
        let mut ws = workspace();
        let f = set(&mut ws, src);
        let snapshot = ws.snapshot();
        let lint = snapshot.file(&f).unwrap().lint().unwrap();
        assert_eq!(lint.len(), count, "{src}: {lint:?}");
        assert!(
            lint.iter()
                .all(|d| d.code == cpl_diag::lint::NONE_CHECK_UNWRAP.code),
            "{lint:?}"
        );
    }
}

#[test]
fn unread_fields_ignore_constructor_labels() {
    for (src, expected) in [
        (
            include_str!("../../../../spec/lints/unread_field/before.cp"),
            vec!["y"],
        ),
        (
            include_str!("../../../../spec/lints/unread_field/after.cp"),
            vec![],
        ),
        (
            include_str!("../../../../spec/lints/unread_field/near_miss.cp"),
            vec![],
        ),
        (
            "struct A(x: Int)\nstruct B(x: Int)\nprint(A(1).x)\n",
            vec!["x"],
        ),
        (
            "struct A:\n    var x: Int\nvar a = A(1)\na.x = 3\n",
            vec!["x"],
        ),
        (
            "struct A:\n    x: Int\n    fn get(self) -> Int = x\nprint(A(1).get())\n",
            vec![],
        ),
    ] {
        let mut ws = workspace();
        let f = set(&mut ws, src);
        let snapshot = ws.snapshot();
        let lint = snapshot.file(&f).unwrap().lint().unwrap();
        assert!(
            lint.iter()
                .all(|d| d.code == cpl_diag::lint::UNREAD_FIELD.code),
            "{src}: {lint:?}"
        );
        let fields: Vec<_> = lint
            .iter()
            .map(|d| &src[d.span.start as usize..d.span.end as usize])
            .collect();
        assert_eq!(fields, expected, "{src}");
    }
}

#[test]
fn literal_keys_warn_only_on_source_keyed_slices() {
    for (src, count) in [
        (
            include_str!("../../../../spec/conformance/core-04/d2-counter-loop-lint.cp"),
            1,
        ),
        (
            include_str!("../../../../spec/conformance/core-04/d2-slice-loop-over-keys.cp"),
            0,
        ),
        (
            "let xs = [1, 2, 3]\nlet w = xs[1..3]\nfor k in 0..xs.len: print(w[k])\n",
            0,
        ),
        (
            include_str!("../../../../spec/checker-lints/literal_slice_index/before.cp"),
            1,
        ),
        (
            include_str!("../../../../spec/checker-lints/literal_slice_index/after.cp"),
            0,
        ),
        (
            include_str!("../../../../spec/checker-lints/literal_slice_index/near_miss.cp"),
            0,
        ),
        ("let xs = [1, 2, 3]\nprint(xs[1])\n", 0),
        (
            "let xs = [1, 2, 3]\nlet w = xs[1..3]\nlet k = read<Int>()\nprint(w[k])\n",
            0,
        ),
        (
            "let xs = [1, 2, 3]\nlet w = xs[1..3].rebase\nprint(w[0])\n",
            0,
        ),
    ] {
        let mut ws = workspace();
        let file = set(&mut ws, src);
        let snap = ws.snapshot();
        let lint = snap.file(&file).unwrap().lint().unwrap();
        assert_eq!(lint.len(), count, "{src}: {lint:?}");
        assert!(lint
            .iter()
            .all(|d| d.code == cpl_diag::codes::LITERAL_SLICE_INDEX));
    }
}

#[test]
fn index_only_loop_requires_every_counter_use_to_read_the_same_list() {
    for (src, count) in [
        (
            include_str!("../../../../spec/lints/index_only_loop/before.cp"),
            1,
        ),
        (
            include_str!("../../../../spec/lints/index_only_loop/after.cp"),
            0,
        ),
        (
            include_str!("../../../../spec/lints/index_only_loop/near_miss.cp"),
            0,
        ),
        (
            "let xs = [1, 2]\nfor i in 0..xs.len: print(xs[i], xs[i])\n",
            1,
        ),
        (
            "let xs = [1, 2]\nlet ys = [2, 3]\nfor i in 0..xs.len: print(xs[i], ys[i])\n",
            0,
        ),
        ("let xs = [1, 2]\nfor i in 0..=xs.len: print(xs[i])\n", 0),
    ] {
        let mut ws = workspace();
        let file = set(&mut ws, src);
        let snap = ws.snapshot();
        let lint = snap.file(&file).unwrap().lint().unwrap();
        assert_eq!(lint.len(), count, "{src}: {lint:?}");
        assert!(lint
            .iter()
            .all(|d| d.code == cpl_diag::lint::INDEX_ONLY_LOOP.code));
    }
}

#[test]
fn accumulation_lints_require_a_single_independent_step() {
    macro_rules! published {
        ($rule:literal, $case:literal) => {
            include_str!(concat!("../../../../spec/lints/", $rule, "/", $case, ".cp"))
        };
    }
    for (src, expected) in [
        (published!("loop_reduction", "before"), vec!["L0504", "L0504"]),
        (published!("loop_reduction", "after"), vec![]),
        (published!("loop_reduction", "near_miss"), vec![]),
        (published!("push_loop", "before"), vec!["L0507"]),
        (published!("push_loop", "after"), vec![]),
        (published!("push_loop", "near_miss"), vec![]),
        ("var low: ?Int = None\nfor i in 1..5: low min= i\nprint(low!)\n", vec!["L0504"]),
        ("var hi: ?Int = None\nfor i in 1..5: hi max= i\nprint(hi!)\n", vec!["L0504"]),
        ("var n = 0\nfor i in 1..5 if i > 2: n += 1\nprint(n)\n", vec!["L0504"]),
        ("var n = 0\nfor i in 1..5: n += n + i\nprint(n)\n", vec![]),
        ("var a: List<Int> = []\nfor i in 1..5: a.push(a.len + i)\nprint(a)\n", vec![]),
        ("fn total(xs: List<Int>) -> Int:\n    var n = 0\n    for x in xs: n += x\n    n\nprint(total([3]))\n", vec!["L0504"]),
    ] {
        let mut ws = workspace();
        let file = set(&mut ws, src);
        let snap = ws.snapshot();
        let lint = snap.file(&file).unwrap().lint().unwrap();
        assert_eq!(lint.iter().map(|d| d.code.0).collect::<Vec<_>>(), expected, "{src}: {lint:?}");
    }
}

#[test]
fn paren_lints_use_the_resolved_call_and_preserve_checker_errors() {
    for (before, after) in [
        ("xs.sum", "xs.sum()"),
        ("xs.sorted.len", "xs.sorted().len"),
        ("xs.len()", "xs.len"),
    ] {
        let mut ws = workspace();
        let src = format!("let xs = [3, 1, 2]\nprint({before})\n");
        let id = set(&mut ws, &src);
        let snap = ws.snapshot();
        let file = snap.file(&id).unwrap();
        let errors = file.diagnostics(Depth::Full).unwrap();
        assert!(errors.iter().any(|d| d.code.0.starts_with('E')));
        let lint = file.lint().unwrap();
        assert_eq!(lint[0].code.0, "L0608", "{lint:?}");
        let (preview, _) = snap.fixed(std::slice::from_ref(&id)).unwrap();
        assert_eq!(
            &**preview.file(&id).unwrap().text(),
            src.replace(before, after)
        );
    }
    for src in [
        "struct Z(v: Int)\nimpl Z:\n    fn f(self, x: Int) -> Int = self.v + x\nprint(Z(1).f)\n",
        "struct Z(v: Int)\nimpl Z:\n    fn f(self, x: Int) -> Int = self.v + x\nprint([2].sorted(by: Z(1).f))\n",
        "let xs = [1]\nwith lint(missing_parens: allow):\n    print(xs.sum)\n",
    ] {
        let mut ws = workspace();
        let id = set(&mut ws, src);
        let lint = ws.snapshot().file(&id).unwrap().lint().unwrap();
        assert!(lint.iter().all(|d| d.code.0 != "L0608"), "{lint:?}");
    }
}
