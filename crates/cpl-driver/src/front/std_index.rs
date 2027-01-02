//! `lib_manifest(std)` and `std_imports(module)`: what a program's load reads of std, held in std's
//! artifact so that a load parses no std module.
use super::*;
use cpl_persist::Decode;

/// `lib_manifest(std)`: where each std module is in `StdModules`, and what the core and prelude
/// modules say of every program. It reads each module's `use` lines and role, so an edit
/// inside a body leaves it equal.
pub struct LibManifest;
impl Query for LibManifest {
    type Key = LibId;
    type Value = Manifest;
    const NAME: &'static str = "lib_manifest";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, lib: &LibId) -> Result<Manifest, DbError> {
        // A directory has no file-list input. Its manifest contains the
        // modules reached from this root, in the order loaded.
        if let Some(root) = lib.root() {
            let loaded = db.get::<Loads>(root)?.0;
            let names = loaded
                .module_map
                .keys()
                .iter()
                .filter(|key| &key.lib == lib)
                .map(|key| key.path.to_string())
                .collect();
            return Ok(Manifest::made(lib, names, None, BTreeMap::new(), None));
        }
        let names = db.input::<StdModules>(&())?.unwrap_or_default();
        // Each module is parsed alone, so they are parsed side by side first.
        db.each(&names[..], |db, n| db.get::<StdParsed>(n));
        let modules = (names.iter())
            .map(|n| db.get::<StdParsed>(n).map(|StdModule(p)| p))
            .collect::<Result<Vec<_>, _>>()?;
        let marked = |r| (modules.iter()).position(|p| module_role(&p.items) == Some(r));
        let mut prelude = BTreeMap::new();
        if let Some(p) = marked(Role::Prelude).map(|i| &modules[i]) {
            for (module, u, _) in uses(&p.items) {
                for n in u.names().iter().flat_map(ast::UseNames::names) {
                    prelude.insert(n.text().to_string(), module.clone());
                }
            }
        }
        let prelude_module = marked(Role::Prelude).map(|i| names[i].clone());
        Ok(Manifest::made(
            lib,
            names,
            marked(Role::Core),
            prelude,
            prelude_module,
        ))
    }
}

/// An edit to another module's prelude or position cannot change the
/// home of generated records.
pub(crate) struct CoreModule;
impl Query for CoreModule {
    type Key = ();
    type Value = Option<ModRef>;
    const NAME: &'static str = "core_module";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, _: &()) -> Result<Self::Value, DbError> {
        let manifest = db.get::<LibManifest>(&LibId::Std)?;
        Ok(manifest.core.map(|i| manifest.module_map.keys()[i].clone()))
    }
}

/// Only the first item supplies the identity for records, both when
/// building the library and when a program extends it.
pub(crate) struct CoreFirst;
impl Query for CoreFirst {
    type Key = ();
    type Value = Option<ItemId>;
    const NAME: &'static str = "core_first";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, _: &()) -> Result<Self::Value, DbError> {
        let Some(key) = db.get::<CoreModule>(&())? else {
            return Ok(None);
        };
        Ok(db.get::<ModuleItems>(&key)?.first().cloned())
    }
}

impl Manifest {
    fn made(
        lib: &LibId,
        names: Arc<[String]>,
        core: Option<usize>,
        prelude: BTreeMap<String, String>,
        prelude_module: Option<String>,
    ) -> Manifest {
        Manifest {
            module_map: ModuleMap::new(names.iter().map(|name| (lib.clone(), name.as_str()))),
            index: Arc::new(
                (names.iter().enumerate())
                    .map(|(i, n)| (n.clone(), i))
                    .collect(),
            ),
            prelude_module,
            names,
            core,
            prelude_modules: (prelude.values().cloned())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect(),
            prelude: Arc::new(prelude),
        }
    }
}

/// A library’s modules and the roles it supplies to the loader.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Manifest {
    pub module_map: ModuleMap,
    /// In load order. For std the core comes first, followed by modules by name.
    pub names: Arc<[String]>,
    pub(super) index: Arc<BTreeMap<String, usize>>,
    /// The module marked `@role(core)`, which every module uses (R11.6).
    pub core: Option<usize>,
    /// Each prelude name and the module it is from.
    pub prelude: Arc<BTreeMap<String, String>>,
    /// The modules prelude names are from, sorted, each once.
    pub(super) prelude_modules: Arc<[String]>,
    /// The module marked `@role(prelude)`, whose `use`s every program has (R11.6).
    pub prelude_module: Option<String>,
}

/// `std_imports(module)`: each `use` line of std's module `module`, as the path it names and
/// where. It reads only `use` lines, so an edit anywhere else gives an equal answer.
pub struct StdImports;
impl Query for StdImports {
    type Key = String;
    type Value = StdUses;
    const NAME: &'static str = "std_imports";
    const STAGE: Topic = Topic::Parse;
    fn compute(db: &Computing<Self>, name: &String) -> Result<StdUses, DbError> {
        let StdModule(p) = db.get::<StdParsed>(name)?;
        Ok(StdUses(
            uses(&p.items).map(|(to, _, at)| (to, at)).collect(),
        ))
    }
}

/// `std_text(module)`: std module `module`'s text, where each of its items starts, and what
/// reading it said: what a program's load holds of a std module, so the load parses none.
pub struct StdTexted;
impl Query for StdTexted {
    type Key = String;
    type Value = StdText;
    const NAME: &'static str = "std_text";
    const STAGE: Topic = Topic::Parse;
    fn compute(db: &Computing<Self>, name: &String) -> Result<StdText, DbError> {
        let StdModule(p) = db.get::<StdParsed>(name)?;
        Ok(StdText {
            text: p.text.clone(),
            unread: p.unread.clone(),
        })
    }
}

/// One std module as `std_text` reads it.
#[derive(Clone)]
pub struct StdText {
    pub text: Text,
    pub unread: Unread,
}

impl PartialEq for StdText {
    fn eq(&self, o: &StdText) -> bool {
        (self.text.name == o.text.name && self.text.text == o.text.text)
            && (self.text.starts() == o.text.starts() && self.unread == o.unread)
    }
}
impl Eq for StdText {}

impl cpl_base::show::Show for StdText {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        use cpl_base::log::Val;
        out.field("name", Val::Text(self.text.name.to_string()));
        out.count("bytes", self.text.text.len());
        out.count("unread", self.unread.0.len());
    }
}

/// One std module's `use` lines, as `std_imports` reads them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct StdUses(pub Arc<[(String, SourceId)]>);

#[cfg(not(target_arch = "wasm32"))]
impl cpl_persist::Encode for Manifest {
    fn encode(&self, cx: &mut cpl_persist::EncodeCx) {
        self.names.to_vec().encode(cx);
        self.core.encode(cx);
        self.prelude.encode(cx);
        self.prelude_module.encode(cx);
    }
}

impl cpl_persist::Decode for Manifest {
    fn decode(cx: &mut cpl_persist::DecodeCx<'_>) -> Result<Manifest, cpl_persist::Bad> {
        let names: Vec<String> = Decode::decode(cx)?;
        let core: Option<usize> = Decode::decode(cx)?;
        let prelude: BTreeMap<String, String> = Decode::decode(cx)?;
        let prelude_module: Option<String> = Decode::decode(cx)?;
        let known = |n: &String| names.contains(n);
        if core.is_some_and(|c| c >= names.len())
            || !prelude_module.as_ref().is_none_or(known)
            || !prelude.values().all(known)
        {
            return Err(cx.bad("std's index names a module it lacks"));
        }
        Ok(Manifest::made(
            &LibId::Std,
            names.into(),
            core,
            prelude,
            prelude_module,
        ))
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl cpl_persist::Encode for StdUses {
    fn encode(&self, cx: &mut cpl_persist::EncodeCx) {
        self.0.to_vec().encode(cx);
    }
}

impl cpl_persist::Decode for StdUses {
    fn decode(cx: &mut cpl_persist::DecodeCx<'_>) -> Result<StdUses, cpl_persist::Bad> {
        Ok(StdUses(Vec::<(String, SourceId)>::decode(cx)?.into()))
    }
}
