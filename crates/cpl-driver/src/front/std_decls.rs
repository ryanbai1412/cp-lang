//! Std's declarations: per import group, merged once, with the variadic forms, records and
//! the groups themselves (`std_components`).
use super::*;

/// `std_collected()`: std's declarations, prepared from every module's `std_read` in one pass:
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
        let (mods, reads, records) = std_reads(db)?;
        let salt = db.input::<StdKeysSalt>(&())?.unwrap_or(0);
        Ok(Shared(Arc::new(cpl_items::decls::read::prepare_read(
            &mods, &reads, &records, salt,
        ))))
    }
}

/// `std_group(c)`: group `c` of [`StdComponents`], its modules' declarations made alone over the
/// merge of the groups it reads (contract 02, "Std groups"). Builds read std in one pass now;
/// the tests keep the by-groups path to hold the two equal.
#[cfg(test)]
pub struct StdGroupDecls;
#[cfg(test)]
impl Query for StdGroupDecls {
    type Key = usize;
    type Value = Shared<cpl_items::decls::Prepared>;
    const NAME: &'static str = "std_group";
    const STAGE: Topic = Topic::Decls;
    fn compute(
        db: &Computing<Self>,
        c: &usize,
    ) -> Result<Shared<cpl_items::decls::Prepared>, DbError> {
        Ok(Shared(Arc::new(cpl_items::decls::prepare_group(
            &DbStd(db),
            *c,
        )?)))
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
        let names = db.get::<StdIndexed>(&())?.names;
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
        for n in db.get::<StdIndexed>(&())?.names.iter() {
            for s in db.get::<StdRecords>(n)?.0.shapes.iter() {
                out.by_shape.entry(s.clone()).or_default().push(n.clone());
            }
        }
        Ok(Shared(Arc::new(out)))
    }
}

/// `db` as what making std's declarations reads.
#[cfg(test)]
pub(crate) struct DbStd<'a>(pub &'a Db);
#[cfg(test)]
impl cpl_items::decls::Cx for DbStd<'_> {
    type Error = DbError;
    fn components(&self) -> Result<Arc<[StdComponent]>, DbError> {
        self.0.get::<StdComponents>(&())
    }
    fn reads(&self) -> Result<StdReads, DbError> {
        std_reads(self.0)
    }
    fn salt(&self) -> Result<u64, DbError> {
        Ok(self.0.input::<StdKeysSalt>(&())?.unwrap_or(0))
    }
    fn group(&self, c: usize) -> Result<Arc<cpl_items::decls::Prepared>, DbError> {
        Ok(self.0.get::<StdGroupDecls>(&c)?.0)
    }
}

/// Each std module of `db` and its `std_read`, in `StdModules` order.
pub(crate) fn std_reads(db: &Db) -> Result<StdReads, DbError> {
    let names = db.get::<StdIndexed>(&())?.names;
    // Each module is read alone, so they are read side by side first.
    db.each(&names[..], |db, n| {
        (db.get::<StdRead>(n), db.get::<StdRecords>(n))
    });
    let mods = (names.iter())
        .map(|n| db.get::<StdParsed>(n).map(|StdModule(p)| p.module()))
        .collect::<Result<_, _>>()?;
    let reads = (names.iter())
        .map(|n| db.get::<StdRead>(n).map(|StdForms(r)| r))
        .collect::<Result<_, _>>()?;
    let records = (names.iter())
        .map(|n| db.get::<StdRecords>(n).map(|StdWritten(r)| r))
        .collect::<Result<_, _>>()?;
    Ok((mods, reads, records))
}

/// `std_components`: std's modules grouped so each group's declarations are made alone, over
/// the groups it imports. A module's edges are what it names: its `use`s, and the core, whose
/// names every module has (R11.6). A group is one cycle of those edges, or one module in none;
/// the groups come imports first, ties by their first module's place in `StdModules`.
pub struct StdComponents;
impl Query for StdComponents {
    type Key = ();
    type Value = Arc<[StdComponent]>;
    const NAME: &'static str = "std_components";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, _: &()) -> Result<Arc<[StdComponent]>, DbError> {
        let std = db.get::<StdIndexed>(&())?;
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
