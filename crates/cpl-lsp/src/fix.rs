//! `cpl fix`, the one fix path behind the command, the editor's fix-all
//! and the playground: each error's checked fix, round after round, then,
//! once the file checks clean, the lint fixes and codemods.

use cpl_diag::Diagnostic;
use cpl_facade::Session;

/// `text` fixed in `db` under `key`: the fixed text, how many fixes were
/// applied, and the errors left.
pub fn document(
    db: &mut Session,
    key: &str,
    text: &str,
    config: &cpl_lint::Config,
) -> (String, usize, Vec<Diagnostic>) {
    // cpl-next's parser owns the spelling rules (`::<T>` is its E0503, R01.3.4), so its fixes
    // go first; the old checker no longer reports them.
    let spelled = cpl_next_syntax::parse(text);
    let (text, respelled) = cpl_diag::splice_fixes(text, &spelled.diagnostics);
    let (fixed, applied, left) = db.apply_error_fixes_in(key, &text);
    let applied = applied + respelled;
    if !left.is_empty() {
        return (fixed, applied, left);
    }
    let (linted, n) = cpl_lint::fix_in(db, key, &fixed, config, cpl_facade::Layer::Built);
    (linted, applied + n, left)
}
