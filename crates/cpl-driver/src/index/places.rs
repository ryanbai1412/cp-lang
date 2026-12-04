//! Where a checked body's facts, keyed by node id, lie in the program's file.
use super::*;

/// Where the node ids of each item a checked body's facts name lie in the program's file
/// (`spans`): what turns a fact, keyed by node id, into text (check.md 3).
pub(super) struct Places(BTreeMap<ItemId, Option<Placed>>);

/// One item's node spans in the file, and where its text starts.
struct Placed {
    spans: Arc<[Span]>,
    start: u32,
}

impl Places {
    pub(super) fn of<'t>(
        db: &Db,
        bodies: impl Iterator<Item = &'t TypedFn>,
    ) -> Result<Places, DbError> {
        let mut out = BTreeMap::new();
        for typed in bodies {
            let items = (typed.resolved.iter().map(|r| &r.at.item))
                .chain(typed.scopes.iter().map(|s| &s.first.item));
            for item in items {
                if !out.contains_key(item) {
                    let at = db.get::<ItemSpans>(item)?.zip(db.get::<ItemAt>(item)?);
                    out.insert(
                        item.clone(),
                        at.map(|(spans, start)| Placed { spans, start }),
                    );
                }
            }
        }
        Ok(Places(out))
    }

    /// Where node `at` lies in the file.
    pub(super) fn file(&self, at: &NodeRef) -> Option<Span> {
        let placed = self.0.get(&at.item)?.as_ref()?;
        placed.spans.get(at.node.0 as usize).copied()
    }

    /// Where node `at` lies in its item.
    pub(super) fn local(&self, at: &NodeRef) -> Option<Span> {
        let start = self.0.get(&at.item)?.as_ref()?.start;
        let s = self.file(at)?;
        Some(Span::new(s.start - start, s.end - start))
    }

    /// What scope `s` covers in the file.
    pub(super) fn covered(&self, s: &Scoped) -> Option<Span> {
        let last = NodeRef {
            item: s.first.item.clone(),
            node: s.last,
        };
        let (first, last) = (self.file(&s.first)?, self.file(&last)?);
        Some(Span::new(first.start, last.end))
    }
}
