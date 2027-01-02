//! Std declarations are collected in one pass. Import components group
//! the separate checks of std bodies.
use super::*;

/// `std_collected()`: std's declarations, prepared from every module's `module_forms` in one pass:
/// what std's answers ([`StdSignature`] and the rest) read until each is its own query (items.md
/// I7).
pub struct StdCollected;
impl Query for StdCollected {
    type Key = ();
    type Value = Shared<cpl_items::decls::Prepared>;
    const NAME: &'static str = "std_collected";
    const STAGE: Topic = Topic::Decls;
    fn compute(
        db: &Computing<Self>,
        _: &(),
    ) -> Result<Shared<cpl_items::decls::Prepared>, DbError> {
        let prepared = cpl_items::decls::read::prepare_library(&LibraryInputs(db))?;
        Ok(Shared(Arc::new(prepared)))
    }
}

struct LibraryInputs<'a>(&'a Db);

impl cpl_items::Cx for LibraryInputs<'_> {
    type Error = DbError;

    fn reads(&self) -> Result<StdReads, DbError> {
        std_reads(self.0)
    }

    fn salt(&self) -> Result<u64, DbError> {
        Ok(self.0.input::<StdKeysSalt>(&())?.unwrap_or(0))
    }
}

/// `std_variadics(module)`: each fn of std's module `module` with a last `..xs` parameter,
/// with its other labels (`records::variadic_fns`). It reads only signatures.
pub struct StdVariadics;
impl Query for StdVariadics {
    type Key = String;
    type Value = StdFixed;
    const NAME: &'static str = "std_variadics";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, name: &String) -> Result<StdFixed, DbError> {
        let StdModule(p) = db.get::<StdParsed>(name)?;
        Ok(StdFixed(
            cpl_items::records::variadic_fns(&p.module()).into(),
        ))
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct StdFixed(pub Arc<[(String, Vec<String>)]>);

/// `std_records(module)`: the record shapes, `without` forms and rows std's module `module`
/// writes, bodies too, so a body edit that writes none new gives an equal answer.
pub struct StdRecords;
impl Query for StdRecords {
    type Key = String;
    type Value = StdWritten;
    const NAME: &'static str = "std_records";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, name: &String) -> Result<StdWritten, DbError> {
        let names = db.get::<LibManifest>(&LibId::Std)?.names;
        let fns = (names.iter())
            .map(|n| db.get::<StdVariadics>(n).map(|StdFixed(f)| f))
            .collect::<Result<Vec<_>, _>>()?;
        let variadics: Vec<_> = fns.iter().flat_map(|f| f.iter().cloned()).collect();
        let StdModule(p) = db.get::<StdParsed>(name)?;
        let m = p.module();
        Ok(StdWritten(Arc::new(cpl_items::records::written(
            std::slice::from_ref(&m),
            &variadics,
        ))))
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct StdWritten(pub Arc<cpl_items::records::Written>);

/// `std_shape_writers()`: each record shape std writes and the std modules writing it, so a
/// program finds which core records it sees without reading std's source.
pub(crate) struct StdShapeWriters;
impl Query for StdShapeWriters {
    type Key = ();
    type Value = Shared<cpl_items::records::ShapeWriters>;
    const NAME: &'static str = "std_shape_writers";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, _: &()) -> Result<Self::Value, DbError> {
        let mut out = cpl_items::records::ShapeWriters::default();
        for n in db.get::<LibManifest>(&LibId::Std)?.names.iter() {
            for s in db.get::<StdRecords>(n)?.0.shapes.iter() {
                out.by_shape.entry(s.clone()).or_default().push(n.clone());
            }
        }
        Ok(Shared(Arc::new(out)))
    }
}

/// Each std module of `db` and its `module_forms`, in `StdModules` order.
pub(crate) fn std_reads(db: &Db) -> Result<StdReads, DbError> {
    let manifest = db.get::<LibManifest>(&LibId::Std)?;
    let names = &manifest.names;
    let keys = manifest.module_map.keys();
    db.each(keys, |db, key| {
        (
            db.get::<ModuleForms>(key),
            db.get::<StdRecords>(&key.path.to_string()),
        )
    });
    let mods = names
        .iter()
        .map(|n| db.get::<StdParsed>(n).map(|StdModule(p)| p.module()))
        .collect::<Result<_, _>>()?;
    let reads = keys
        .iter()
        .map(|key| db.get::<ModuleForms>(key))
        .collect::<Result<_, _>>()?;
    let records = (names.iter())
        .map(|n| db.get::<StdRecords>(n).map(|StdWritten(r)| r))
        .collect::<Result<_, _>>()?;
    Ok((mods, reads, records))
}

/// `std_components`: import groups for checking std bodies. A module reads its
/// `use`s and the core, whose
/// names every module has (R11.6). A group is one cycle of those edges, or one module in none;
/// the groups come imports first, ties by their first module's place in `StdModules`.
pub struct StdComponents;
impl Query for StdComponents {
    type Key = ();
    type Value = Arc<[StdComponent]>;
    const NAME: &'static str = "std_components";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, _: &()) -> Result<Arc<[StdComponent]>, DbError> {
        let std = db.get::<LibManifest>(&LibId::Std)?;
        let n = std.names.len();
        let mut edges = vec![Vec::new(); n];
        for (i, e) in edges.iter_mut().enumerate() {
            let StdUses(uses) = db.get::<StdImports>(&std.names[i])?;
            // `use a.b.{C}` reads module `a.b`, and so does `use a.b.C`.
            let module = |m: &str| match std.index.get(m) {
                Some(&j) => Some(j),
                None => m
                    .rsplit_once('.')
                    .and_then(|(p, _)| std.index.get(p).copied()),
            };
            e.extend(uses.iter().filter_map(|(m, _)| module(m)));
            e.extend(std.core.filter(|&c| c != i));
            e.sort_unstable();
            e.dedup();
        }
        Ok(components(&edges).into())
    }
}

impl cpl_base::show::Show for StdFixed {
    fn show(&self, names: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        self.0.show(names, out);
    }
}
impl cpl_base::show::Show for StdWritten {
    fn show(&self, names: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        self.0.show(names, out);
    }
}
