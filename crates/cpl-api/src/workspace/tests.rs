//! Workspace revisions, snapshots and diagnostics by depth (core.md §3).
use super::{Change, Depth, Workspace};
use cpl_diag::FileId;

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
    assert_eq!(s.file(&f).unwrap().diagnostics(Depth::Full), vec![]);
}

#[test]
fn a_type_error_is_full_but_not_syntax() {
    let mut ws = Workspace::closed();
    let f = set(&mut ws, "let x: Int = \"a\"\nprint(x)\n");
    let s = ws.snapshot();
    let file = s.file(&f).unwrap();
    assert_eq!(file.diagnostics(Depth::Syntax), vec![]);
    let full = file.diagnostics(Depth::Full);
    assert_eq!(full.len(), 1, "{full:?}");
    assert_eq!(&file.text()[full[0].span.start as usize..][..3], "\"a\"");
}

#[test]
fn a_parse_error_is_a_syntax_diagnostic() {
    let mut ws = Workspace::closed();
    let f = set(&mut ws, "let x = (1 +\nprint(x)\n");
    let s = ws.snapshot();
    assert!(!s.file(&f).unwrap().diagnostics(Depth::Syntax).is_empty());
}

#[test]
fn a_snapshot_keeps_its_revision_after_an_edit() {
    let mut ws = Workspace::closed();
    let f = set(&mut ws, "print(1)\n");
    let before = ws.snapshot();
    set(&mut ws, "print(\"a\" + 1)\n");
    let after = ws.snapshot();
    assert_eq!((before.revision(), after.revision()), (1, 2));
    assert_eq!(before.file(&f).unwrap().diagnostics(Depth::Full), vec![]);
    assert!(!after.file(&f).unwrap().diagnostics(Depth::Full).is_empty());
    assert_eq!(&**before.file(&f).unwrap().text(), "print(1)\n");
}
