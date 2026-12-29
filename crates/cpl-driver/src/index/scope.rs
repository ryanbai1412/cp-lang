//! Reads scope alone decides (check.md 6.5, K7): each names what its binder declares.
use super::*;

/// Each read in the program's file that meets a lexical binder, given what that binder's
/// name declares where no body named it: a read a body leaves unrecorded (a default's lambda,
/// a trait impl's untyped parameter) still finds its binder. `out` stays in `merge` order.
pub(super) fn fill(db: &Db, root: &FileId, out: &mut Vec<Indexed>) -> Result<(), DbError> {
    let Some(file) = db.get::<crate::front::items::Parse>(root)? else {
        return Ok(());
    };
    let found = |out: &[Indexed], at: Span, declares: bool| {
        (out.binary_search_by_key(&(at.start, at.end, !declares), |n| {
            (n.at.start, n.at.end, !n.declares)
        }))
        .ok()
    };
    let mut added = Vec::new();
    for m in cpl_syntax::scope::meets(&SyntaxNode::new_root(file.green)) {
        let (read, binder) = (m.read.span(), m.binder.span());
        let Some(b) = found(out, binder, true).map(|k| out[k].clone()) else {
            continue;
        };
        let named = Indexed {
            at: read,
            declares: false,
            seen_from: read.end,
            site: None,
            ..b
        };
        match found(out, read, false) {
            Some(k) if out[k].decl.is_none() => out[k] = named,
            Some(_) => {}
            None => added.push(named),
        }
    }
    out.extend(added);
    merge(out);
    Ok(())
}
