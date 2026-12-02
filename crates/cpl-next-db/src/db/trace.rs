//! What a logged database says about its queries (signals.md 4.2): a `query` scope around each
//! computation, holding what it emits, and a `hit` event for each answer read from the memo
//! table, so a trace shows everything a query read, computed or not.
use super::{Answer, Db, Memo, Query};
use cpl_next_base::ids::ItemNo;
use cpl_next_base::log::{Level, Scope, Topic, Val};
use cpl_next_base::show::{Names, Shown};
use std::any::TypeId;
use std::collections::HashMap;

/// Opens a `query` scope while `Q` computes at `key`, when the log wants it; what the
/// computation emits nests inside.
pub(super) fn computing<'d, Q: Query>(db: &'d Db, key: &Q::Key) -> Option<Scope<'d>> {
    let log = db.log();
    if !log.wants(Topic::Query, Level::Trace) {
        return None;
    }
    let shown = Shown::of(key, &DbNames(db));
    let at = shown.item.as_deref().map_or(log, |i| log.at(i));
    at.on(Topic::Query, Level::Trace).then(|| {
        let mut fields = shown.fields;
        fields.push(("stage", Val::Str(Q::STAGE.name())));
        at.emit(Topic::Query, Level::Trace, Q::NAME, &fields);
        log.open()
    })
}

/// Names from the driver's namer, which reads only answers already held (`Db::peek_all`).
pub(super) struct DbNames<'a>(pub(super) &'a Db);
impl Names for DbNames<'_> {
    fn item(&self, no: ItemNo) -> Option<String> {
        self.0.names.as_ref()?(self.0, no)
    }
}

/// Whether the log wants reads and `key` holds an answer already verified this revision: what
/// `read_cycle` then reads without computing.
pub(super) fn held<Q: Query>(db: &Db, key: &Q::Key) -> bool {
    if !db.log().wants(Topic::Query, Level::Trace) {
        return false;
    }
    let mut st = db.lock();
    let rev = st.revision;
    (st.memos.get_mut(&TypeId::of::<Q>()))
        .and_then(|t| {
            t.as_any_mut()
                .downcast_mut::<HashMap<Q::Key, Memo<Answer<Q>>>>()
        })
        .and_then(|t| t.get(key))
        .is_some_and(|m| m.verified == rev && m.provisional.is_none())
}

/// A read of `key`'s held answer: the query's name, its key's fields and `hit=true`.
pub(super) fn hit<Q: Query>(db: &Db, key: &Q::Key) {
    let log = db.log();
    let shown = Shown::of(key, &DbNames(db));
    let at = shown.item.as_deref().map_or(log, |i| log.at(i));
    if at.on(Topic::Query, Level::Trace) {
        let mut fields = shown.fields;
        fields.push(("stage", Val::Str(Q::STAGE.name())));
        fields.push(("hit", Val::Bool(true)));
        at.emit(Topic::Query, Level::Trace, Q::NAME, &fields);
    }
}
