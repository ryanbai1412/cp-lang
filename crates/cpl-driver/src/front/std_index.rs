//! `std_index()` and `std_imports(module)`: what a program's load reads of std, held in std's
//! artifact so that a load parses no std module.
use super::*;
use cpl_persist::Decode;

/// `std_index()`: where each std module is in `StdModules`, and what the core and prelude
/// modules say of every program. It reads each module's `use` lines and role, so an edit
/// inside a body leaves it equal.
pub struct StdIndexed;
impl Query for StdIndexed {
    type Key = ();
    type Value = StdIndex;
    const NAME: &'static str = "std_index";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, _: &()) -> Result<StdIndex, DbError> {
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
        Ok(StdIndex::made(
            names,
            marked(Role::Core),
            prelude,
            prelude_module,
        ))
    }
}

impl StdIndex {
    fn made(
        names: Arc<[String]>,
        core: Option<usize>,
        prelude: BTreeMap<String, String>,
        prelude_module: Option<String>,
    ) -> StdIndex {
        StdIndex {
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

/// What `std_index` says.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct StdIndex {
    /// The core first, then std's modules by name.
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
impl cpl_persist::Encode for StdIndex {
    fn encode(&self, cx: &mut cpl_persist::EncodeCx) {
        self.names.to_vec().encode(cx);
        self.core.encode(cx);
        self.prelude.encode(cx);
        self.prelude_module.encode(cx);
    }
}

impl cpl_persist::Decode for StdIndex {
    fn decode(cx: &mut cpl_persist::DecodeCx<'_>) -> Result<StdIndex, cpl_persist::Bad> {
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
        Ok(StdIndex::made(names.into(), core, prelude, prelude_module))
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
