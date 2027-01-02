//! Std's artifact (std-artifact.md sections 6 and 7): std's answers and the inputs they read,
//! written through `cpl-persist`, and loaded by checking those inputs still read the same, making
//! std's declarations from the answers and preloading them all in one `Db::write`. They are std's
//! answers until A3a keys them by library; the file and the load are any library's.
use super::answers::{
    ImplsOf, MadeRecords, MarksOf, MethodsOf, OwnNamesOf, RolesOf, RowOwnersOf, StructClaimsOf,
};
use super::queries::Scope;
use super::std_decls::StdShapeWriters;
use super::*;
use crate::db_items::DeclTablesOf;
use cpl_base::ids::StableHasher;
use cpl_db::db::Reads;
use cpl_items::decls::{LibAnswers, ModuleAnswer, Prepared, Signature};
use cpl_items::records::Records;
use cpl_items::scope::OwnNames;
use cpl_persist::{self as file, Want};
use std::hash::Hasher;

/// The payload size an artifact is expected under: four times it is rejected unread.
const BUDGET: u64 = 8 << 20;

const READS: &str = "reads";
const MANIFEST: &str = "std_index";
const OWN_NAMES: &str = "std_own_names";

/// One input std's answers read and what it held when they were made. A file's text is held by
/// its hash: the header's text hash already names the texts, and std's are megabytes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Read {
    Source(FileId, u64),
    Salt(u64),
    Modules(Vec<String>),
}
cpl_persist::persist!(
    enum Read {
        Source(file, text),
        Salt(salt),
        Modules(names),
    }
);

/// Why an artifact was not loaded; the database then computes std from its source.
#[derive(Debug, Clone, PartialEq)]
pub enum Unloaded {
    /// The bytes are not an artifact for this build and these texts.
    Bad(cpl_persist::Bad),
    /// An input its answers read now reads differently.
    Stale(String),
    /// Its answers do not make std's declarations.
    Answers(String),
    Db(DbError),
}

impl From<DbError> for Unloaded {
    fn from(e: DbError) -> Unloaded {
        Unloaded::Db(e)
    }
}

impl From<cpl_persist::Bad> for Unloaded {
    fn from(e: cpl_persist::Bad) -> Unloaded {
        Unloaded::Bad(e)
    }
}

/// Why std's artifact could not be written.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, PartialEq)]
pub enum Unwritten {
    Db(DbError),
    /// An answer the codec cannot write.
    Refused(cpl_persist::Refused),
    /// The answers read an input the artifact does not record.
    Input(&'static str),
}

#[cfg(not(target_arch = "wasm32"))]
impl From<DbError> for Unwritten {
    fn from(e: DbError) -> Unwritten {
        Unwritten::Db(e)
    }
}

fn hash(bytes: &[u8]) -> u64 {
    let mut h = StableHasher::new(0);
    h.write(bytes);
    h.finish()
}

/// `source_hash(f)`: the hash of file `f`'s text, `None` while it has none; held so a run
/// hashes each text once however many artifact reads and headers name it.
pub(crate) struct SourceHashed;
impl Query for SourceHashed {
    type Key = FileId;
    type Value = Option<u64>;
    const NAME: &'static str = "source_hash";
    const STAGE: Topic = Topic::Parse;
    fn compute(db: &Computing<Self>, f: &FileId) -> Result<Option<u64>, DbError> {
        Ok(db.input::<Source>(f)?.map(|t| hash(t.as_bytes())))
    }
}

/// `std_text_hash()`: the hash of std's module names and texts, in load order: what an
/// artifact's header must name.
pub(crate) struct StdTextHashed;
impl Query for StdTextHashed {
    type Key = ();
    type Value = u64;
    const NAME: &'static str = "std_text_hash";
    const STAGE: Topic = Topic::Parse;
    fn compute(db: &Computing<Self>, _: &()) -> Result<u64, DbError> {
        let mut h = StableHasher::new(0);
        for name in db.input::<StdModules>(&())?.iter().flat_map(|m| m.iter()) {
            h.write(name.as_bytes());
            h.write_u8(0);
            let text = db.get::<SourceHashed>(&std_file(name))?;
            h.write_u64(text.unwrap_or_else(|| hash(b"")));
        }
        Ok(h.finish())
    }
}

/// The hash of std's module names and texts, in load order: what an artifact's header must name.
pub fn std_text_hash(db: &Db) -> Result<u64, DbError> {
    db.get::<StdTextHashed>(&())
}

/// What `db` holds now for the input `read` names: equal to `read` while the answers stand.
fn now(db: &Db, read: &Read) -> Result<Option<Read>, DbError> {
    Ok(match read {
        Read::Source(f, _) => (db.get::<SourceHashed>(f)?).map(|h| Read::Source(f.clone(), h)),
        Read::Salt(_) => db.input::<StdKeysSalt>(&())?.map(Read::Salt),
        Read::Modules(_) => db
            .input::<StdModules>(&())?
            .map(|m| Read::Modules(m.to_vec())),
    })
}

/// The input read an answer's input `name` at `key` is, before its value is filled in.
#[cfg(not(target_arch = "wasm32"))]
fn input_read(name: &str, key: &dyn std::any::Any) -> Option<Read> {
    if name == Source::NAME {
        key.downcast_ref::<FileId>()
            .map(|f| Read::Source(f.clone(), 0))
    } else if name == StdKeysSalt::NAME {
        Some(Read::Salt(0))
    } else if name == StdModules::NAME {
        Some(Read::Modules(Vec::new()))
    } else {
        None
    }
}

/// A database that loaded std holds its answers unchecked: each is checked before it is written
/// out again.
#[cfg(not(target_arch = "wasm32"))]
fn check_held(db: &Db) -> Result<(), DbError> {
    let lib = db.get::<StdLibAnswers>(&())?.0;
    for i in &lib.items {
        db.get::<StdSignature>(i)?;
    }
    let manifest = db.get::<LibManifest>(&LibId::Std)?;
    for key in manifest.module_map.keys() {
        db.get::<StdModuleAnswer>(key)?;
        db.get::<OwnNamesOf>(key)?;
    }
    Ok(())
}

/// Std's answers in `db`, made if they are not held, written as an artifact for build `build`.
#[cfg(not(target_arch = "wasm32"))]
pub fn std_artifact(db: &Db, build: u64) -> Result<Vec<u8>, Unwritten> {
    db.get::<StdDecls>(&())?;
    let lib = db.get::<StdLibAnswers>(&())?.0;
    check_held(db)?;
    StdScoped::hold(db)?;
    let libs = db.export::<StdLibAnswers>([()])?;
    let sigs = db.export::<StdSignature>(lib.items.iter().cloned())?;
    let manifest = db.get::<LibManifest>(&LibId::Std)?;
    let keys = manifest.module_map.keys();
    let mods = db.export::<StdModuleAnswer>(keys.iter().cloned())?;
    let owns = db.export::<OwnNamesOf>(keys.iter().cloned())?;
    let records = db.export::<MadeRecords>([Scope::Std])?;
    let (scoped, scoped_reads) = StdScoped::export(db)?;
    let index = db.export::<LibManifest>([LibId::Std])?;
    let shape_writers = db.export::<StdShapeWriters>([()])?;
    let names = manifest.names;
    db.each(&names[..], |db, n| db.get::<StdImports>(n));
    let imports = db.export::<StdImports>(names.iter().cloned())?;
    db.each(&names[..], |db, n| db.get::<StdTexted>(n));
    let texts = db.export::<StdTexted>(names.iter().cloned())?;
    let reads = reads_now(
        db,
        [
            &libs.1,
            &sigs.1,
            &mods.1,
            &owns.1,
            &records.1,
            &index.1,
            &imports.1,
            &texts.1,
            &shape_writers.1,
        ]
        .into_iter()
        .chain(&scoped_reads),
    )?;
    let mut w = file::Writer::new();
    w.section(READS, vec![((), reads)]);
    w.section(StdLibAnswers::NAME, unshared(libs.0));
    w.section(StdSignature::NAME, unshared(sigs.0));
    w.section(StdModuleAnswer::NAME, module_rows(mods.0));
    w.section(OWN_NAMES, module_rows(owns.0));
    let records = records.0.into_iter().map(|(_, r)| ((), r.0)).collect();
    w.section(MadeRecords::NAME, records);
    scoped.write(&mut w);
    w.section(
        MANIFEST,
        index.0.into_iter().map(|(_, v)| ((), v)).collect(),
    );
    let shape_writers = (shape_writers.0.into_iter())
        .map(|(_, w)| ((), w.0))
        .collect();
    w.section(StdShapeWriters::NAME, shape_writers);
    w.section(StdImports::NAME, imports.0);
    // A text is its file's `Source`, which the reads hold; only where items start is written.
    let texts = (texts.0.into_iter()).map(|(n, t)| (n, (t.text.starts(), t.unread)));
    w.section(StdTexted::NAME, texts.collect());
    let head = file::Head {
        key: build,
        lib_text_hash: std_text_hash(db)?,
    };
    Ok(w.finish(head, hash).map_err(Unwritten::Refused)?.bytes)
}

/// Each input `all` read, as it reads in `db` now, sorted.
#[cfg(not(target_arch = "wasm32"))]
fn reads_now<'r>(
    db: &Db,
    all: impl IntoIterator<Item = &'r Reads>,
) -> Result<Vec<Read>, Unwritten> {
    let mut reads = Vec::new();
    for (name, key) in all.into_iter().flat_map(|r| r.inputs()) {
        let read = input_read(name, key);
        let read = read.ok_or(Unwritten::Input(name))?;
        reads.push(now(db, &read)?.ok_or(Unwritten::Input(name))?);
    }
    reads.sort();
    reads.dedup();
    Ok(reads)
}

/// `Q`'s answer for std, which `StdScoped::hold` made, recording the inputs it read.
#[cfg(not(target_arch = "wasm32"))]
fn std_one<Q, V>(db: &Db, reads: &mut Vec<Reads>) -> Result<Arc<V>, DbError>
where
    Q: Query<Key = Scope, Value = Shared<V>>,
    V: Default,
{
    let (mut got, read) = db.export::<Q>([Scope::Std])?;
    reads.push(read);
    Ok(got.pop().map(|(_, v)| v.0).unwrap_or_default())
}

#[cfg(not(target_arch = "wasm32"))]
fn module_rows<V>(answers: Vec<(ModRef, Shared<V>)>) -> Vec<(usize, Arc<V>)> {
    // Db::export returns answers in manifest order. Positions are local to
    // this artifact and never used as database keys.
    answers
        .into_iter()
        .enumerate()
        .map(|(i, (_, a))| (i, a.0))
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn unshared<K, V>(answers: Vec<(K, Shared<V>)>) -> Vec<(K, Arc<V>)> {
    answers.into_iter().map(|(k, v)| (k, v.0)).collect()
}

/// Match one signature to every item before rebuilding any declarations.
fn signatures(
    art: &file::Artifact<'_>,
    lib: &LibAnswers,
) -> Result<Vec<(ItemId, Arc<Signature>)>, Unloaded> {
    let rows = all::<ItemId, Arc<Signature>>(art, StdSignature::NAME)?;
    if rows.len() != lib.items.len() {
        return Err(Unloaded::Answers(
            "signature count differs from item count".into(),
        ));
    }
    let mut sigs: BTreeMap<_, _> = rows.into_iter().collect();
    lib.items
        .iter()
        .map(|i| Some((i.clone(), sigs.remove(i)?)))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| Unloaded::Answers("an item has no signature".into()))
}

/// Validate every recorded dependency before preloading any answer.
fn checked_reads(db: &Db, art: &file::Artifact<'_>) -> Result<Reads, Unloaded> {
    let mut set = Reads::new();
    for read in one::<Vec<Read>>(art, READS)? {
        if now(db, &read)?.as_ref() != Some(&read) {
            return Err(Unloaded::Stale(format!("{read:?}")));
        }
        set = match read {
            Read::Source(f, _) => set.input::<Source>(f),
            Read::Salt(_) => set.input::<StdKeysSalt>(()),
            Read::Modules(_) => set.input::<StdModules>(()),
        };
    }
    Ok(set)
}

/// Loads std's artifact `bytes`, written by build `build`, into `db`: if its inputs read as they
/// did and its answers make std, preloads them and std's declarations in one write, and counts
/// the answers held. Holds nothing otherwise.
pub fn preload_std(db: &Db, build: u64, bytes: &[u8]) -> Result<usize, Unloaded> {
    let at = db.revision();
    let want = Want {
        key: Some(build),
        lib_text_hash: std_text_hash(db)?,
        budget: BUDGET,
    };
    let art = file::open(bytes, &want, hash)?;
    let set = checked_reads(db, &art)?;
    let lib = one::<Arc<LibAnswers>>(&art, StdLibAnswers::NAME)?;
    let items = signatures(&art, &lib)?;
    let index = one::<Manifest>(&art, MANIFEST)?;
    let keys = index.module_map.keys();
    if lib.modules != keys.len() {
        return Err(Unloaded::Answers(
            "module count differs from manifest".into(),
        ));
    }
    let mods: Vec<(ModRef, Arc<ModuleAnswer>)> =
        per_module(&art, StdModuleAnswer::NAME, keys, "answers")?;
    let owns: Vec<(ModRef, Arc<OwnNames>)> = per_module(&art, OWN_NAMES, keys, "own names")?;
    if mods
        .iter()
        .any(|(key, answer)| key.path.as_ref() != answer.name)
    {
        return Err(Unloaded::Answers(
            "module name differs from manifest".into(),
        ));
    }
    let records = one::<Arc<Records>>(&art, MadeRecords::NAME)?;
    let scoped = StdScoped::read(&art)?;
    let shape_writers = one(&art, StdShapeWriters::NAME)?;
    let mut imports: BTreeMap<String, StdUses> = all(&art, StdImports::NAME)?.into_iter().collect();
    let imports = (index.names.iter())
        .map(|n| Some((n.clone(), imports.remove(n)?)))
        .collect::<Option<Vec<_>>>()
        .filter(|_| imports.is_empty())
        .ok_or_else(|| Unloaded::Answers("its modules' imports are not one each".into()))?;
    let texts = std_texts(db, &art, &index.names)?;
    let modules: Vec<ModuleAnswer> = mods.iter().map(|(_, a)| ModuleAnswer::clone(a)).collect();
    let made = Prepared::loaded(&lib, &items, &modules).map_err(|e| Unloaded::Answers(e.0))?;
    let core_first = lib.layer.core_first.clone();
    let shared = |v| Shared(v);
    let held = db.write(|db| -> Result<usize, DbError> {
        Ok(
            db.preload::<StdLibAnswers>(at, vec![((), Shared(lib))], &set)?
                + db.preload::<CoreFirst>(at, vec![((), core_first)], &set)?
                + db.preload::<StdSignature>(
                    at,
                    items.into_iter().map(|(i, s)| (i, shared(s))).collect(),
                    &set,
                )?
                + db.preload::<StdModuleAnswer>(
                    at,
                    mods.into_iter().map(|(m, a)| (m, Shared(a))).collect(),
                    &set,
                )?
                + db.preload::<OwnNamesOf>(
                    at,
                    owns.into_iter().map(|(m, o)| (m, Shared(o))).collect(),
                    &set,
                )?
                + db.preload::<MadeRecords>(at, vec![(Scope::Std, Shared(records))], &set)?
                + scoped.preload(db, at, &set)?
                + db.preload::<StdDecls>(at, vec![((), Shared(Arc::new(made)))], &set)?
                + db.preload::<LibManifest>(at, vec![(LibId::Std, index)], &set)?
                + db.preload::<StdShapeWriters>(at, vec![((), Shared(shape_writers))], &set)?
                + db.preload::<StdImports>(at, imports, &set)?
                + db.preload::<StdTexted>(at, texts, &set)?,
        )
    })?;
    Ok(held)
}

/// Std's answers that are whole-scope folds of its signatures, held so a check need not refold.
struct StdScoped {
    owners: Arc<cpl_items::decls::RowOwners>,
    claims: Arc<cpl_items::sig::StructClaims>,
    roles: Arc<cpl_items::sig::RoleTable>,
    marks: Arc<cpl_items::decls::MarkBuckets>,
    methods: Arc<cpl_items::decls::MethodIndex>,
    impls: Arc<cpl_items::decls::ImplIndex>,
    tables: Arc<cpl_items::decls::DeclTables>,
}

impl StdScoped {
    #[cfg(not(target_arch = "wasm32"))]
    fn hold(db: &Db) -> Result<(), DbError> {
        db.get::<RowOwnersOf>(&Scope::Std)?;
        db.get::<StructClaimsOf>(&Scope::Std)?;
        db.get::<RolesOf>(&Scope::Std)?;
        db.get::<MarksOf>(&Scope::Std)?;
        db.get::<MethodsOf>(&Scope::Std)?;
        db.get::<ImplsOf>(&Scope::Std)?;
        db.get::<DeclTablesOf>(&Scope::Std)?;
        Ok(())
    }
    /// Std's scoped answers, held by `hold`, and the inputs they read.
    #[cfg(not(target_arch = "wasm32"))]
    fn export(db: &Db) -> Result<(StdScoped, Vec<Reads>), DbError> {
        let mut reads = Vec::new();
        let scoped = StdScoped {
            owners: std_one::<RowOwnersOf, _>(db, &mut reads)?,
            claims: std_one::<StructClaimsOf, _>(db, &mut reads)?,
            roles: std_one::<RolesOf, _>(db, &mut reads)?,
            marks: std_one::<MarksOf, _>(db, &mut reads)?,
            methods: std_one::<MethodsOf, _>(db, &mut reads)?,
            impls: std_one::<ImplsOf, _>(db, &mut reads)?,
            tables: std_one::<DeclTablesOf, _>(db, &mut reads)?,
        };
        Ok((scoped, reads))
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn write(self, w: &mut file::Writer) {
        w.section(RowOwnersOf::NAME, vec![((), self.owners)]);
        w.section(StructClaimsOf::NAME, vec![((), self.claims)]);
        w.section(RolesOf::NAME, vec![((), self.roles)]);
        w.section(MarksOf::NAME, vec![((), self.marks)]);
        w.section(MethodsOf::NAME, vec![((), self.methods)]);
        w.section(ImplsOf::NAME, vec![((), self.impls)]);
        w.section(DeclTablesOf::NAME, vec![((), self.tables)]);
    }
    fn read(art: &file::Artifact<'_>) -> Result<StdScoped, Unloaded> {
        Ok(StdScoped {
            owners: one(art, RowOwnersOf::NAME)?,
            claims: one(art, StructClaimsOf::NAME)?,
            roles: one(art, RolesOf::NAME)?,
            marks: one(art, MarksOf::NAME)?,
            methods: one(art, MethodsOf::NAME)?,
            impls: one(art, ImplsOf::NAME)?,
            tables: one(art, DeclTablesOf::NAME)?,
        })
    }
    fn preload(self, db: &Db, at: u64, set: &Reads) -> Result<usize, DbError> {
        Ok(db.preload::<RowOwnersOf>(at, std_scoped(self.owners), set)?
            + db.preload::<StructClaimsOf>(at, std_scoped(self.claims), set)?
            + db.preload::<RolesOf>(at, std_scoped(self.roles), set)?
            + db.preload::<MarksOf>(at, std_scoped(self.marks), set)?
            + db.preload::<MethodsOf>(at, std_scoped(self.methods), set)?
            + db.preload::<ImplsOf>(at, std_scoped(self.impls), set)?
            + db.preload::<DeclTablesOf>(at, std_scoped(self.tables), set)?)
    }
}

fn std_scoped<V>(v: Arc<V>) -> Vec<(Scope, Shared<V>)> {
    vec![(Scope::Std, Shared(v))]
}

/// Section `name` of `art`: one answer per manifest key, in module order.
fn per_module<V>(
    art: &file::Artifact<'_>,
    name: &str,
    keys: &[ModRef],
    what: &str,
) -> Result<Vec<(ModRef, Arc<V>)>, Unloaded>
where
    Arc<V>: file::Decode,
{
    let mut got: Vec<(usize, Arc<V>)> = all(art, name)?;
    got.sort_by_key(|(m, _)| *m);
    if !(got.iter().map(|(m, _)| *m)).eq(0..keys.len()) {
        let why = format!("its modules' {what} are not one each");
        return Err(Unloaded::Answers(why));
    }
    Ok(got.into_iter().map(|(i, v)| (keys[i].clone(), v)).collect())
}

/// Each std module's `std_text` in `art`, in `names`' order: its text is its file's `Source`,
/// which the artifact's reads pin, and its item starts and unread are the artifact's.
fn std_texts(
    db: &Db,
    art: &file::Artifact<'_>,
    names: &[String],
) -> Result<Vec<(String, StdText)>, Unloaded> {
    let mut texts: BTreeMap<String, (Vec<(ItemId, u32)>, Unread)> =
        all(art, StdTexted::NAME)?.into_iter().collect();
    let texts = (names.iter())
        .map(|n| Some((n.clone(), texts.remove(n)?)))
        .collect::<Option<Vec<_>>>()
        .filter(|_| texts.is_empty())
        .ok_or_else(|| Unloaded::Answers("its modules' texts are not one each".into()))?;
    let texts = (texts.into_iter())
        .map(|(n, (starts, unread))| {
            let text = db.input::<Source>(&std_file(&n))?.unwrap_or_default();
            let text = Text::new(&n, text, starts.into_iter().collect());
            Ok((n, StdText { text, unread }))
        })
        .collect::<Result<Vec<_>, DbError>>()?;
    Ok(texts)
}

fn all<K: cpl_persist::Decode, V: cpl_persist::Decode>(
    art: &file::Artifact<'_>,
    name: &str,
) -> Result<Vec<(K, V)>, Unloaded> {
    let got = art.section::<K, V>(name)?;
    Ok(got
        .ok_or_else(|| Unloaded::Answers(format!("no section {name}")))?
        .entries)
}

fn one<V: cpl_persist::Decode>(art: &file::Artifact<'_>, name: &str) -> Result<V, Unloaded> {
    let mut got = all::<(), V>(art, name)?;
    match got.pop() {
        Some((_, v)) if got.is_empty() => Ok(v),
        Some(_) | None => Err(Unloaded::Answers(format!(
            "section {name} is not one answer"
        ))),
    }
}
