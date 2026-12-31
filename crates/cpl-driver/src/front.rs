//! The driver's half of contract 1: the queries that read and parse each module, std's
//! per-module and per-group answers, and `load`, which finds the modules a program needs. The
//! data they make, and every rule they apply, are `cpl_items::modules`'.
pub mod host;
pub mod items;
pub mod queries;
mod std_answers;
mod std_artifact;
mod std_decls;
pub use std_answers::*;
pub use std_artifact::*;
pub use std_decls::*;

use crate::answered::answered;
use cpl_base::ids::FileId;
use cpl_base::ids::{ItemId, SourceId};
use cpl_base::log::Topic;
use cpl_db::db::{Computing, Db, DbError, Input, Query, Shared};
use cpl_diag::Span;
use cpl_items::decls::Role;
use cpl_items::diag::Msg;
use cpl_items::modules::*;
use cpl_syntax::ast::{self, AstNode};
use cpl_syntax::{NodeKind, SyntaxNode};
use items::{self as item_queries, ItemAt, ItemOf, ModuleFile, Parse, Source};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
/// A module read and parsed.
struct Parsed {
    text: Text,
    items: Arc<Items>,
    unread: Unread,
    /// Each inline `mod`'s module and the module it sits in, inner ones first.
    inline: Vec<(String, String, Arc<Items>)>,
}

/// A module's parse is made from its name and text alone, so two with both equal are equal.
impl PartialEq for Parsed {
    fn eq(&self, o: &Self) -> bool {
        self.text.name == o.text.name && self.text.text == o.text.text
    }
}

impl Eq for Parsed {}

/// `std_parsed(module)`: std's module `module` read and parsed from the `Source` of its
/// `std_file`, so an edit to one std module parses only that one again.
pub struct StdParsed;
impl Query for StdParsed {
    type Key = String;
    type Value = StdModule;
    const NAME: &'static str = "std_parsed";
    const STAGE: Topic = Topic::Parse;
    fn compute(db: &Computing<Self>, name: &String) -> Result<StdModule, DbError> {
        let p = match db.input::<Source>(&std_file(name)) {
            Ok(Some(_)) => Parsed::read(db, std_file(name), name)
                .unwrap_or_else(|| Parsed::empty(name, Default::default())),
            Ok(None) => Parsed::empty(name, Default::default()),
            Err(e) => Parsed::empty(name, (vec![Msg::internal(e.to_string())], vec![])),
        };
        Ok(StdModule(Arc::new(p)))
    }
}

/// One std module as `std_parsed` reads it.
#[derive(Clone, PartialEq, Eq)]
pub struct StdModule(Arc<Parsed>);

impl StdModule {
    pub(crate) fn text(&self) -> &Text {
        &self.0.text
    }

    pub(crate) fn items(&self) -> &Items {
        &self.0.items
    }
}

/// Std's modules by name, the core first: each one's text is the `Source` of its `std_file`.
pub struct StdModules;
impl Input for StdModules {
    type Key = ();
    type Value = Arc<[String]>;
    const NAME: &'static str = "StdModules";
}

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
        let core = marked(Role::Core);
        Ok(StdIndex {
            index: Arc::new(
                (names.iter().enumerate())
                    .map(|(i, n)| (n.clone(), i))
                    .collect(),
            ),
            prelude_module: marked(Role::Prelude).map(|i| names[i].clone()),
            names,
            core,
            prelude_modules: (prelude.values().cloned())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect(),
            prelude: Arc::new(prelude),
        })
    }
}

/// What `std_index` says.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct StdIndex {
    /// The core first, then std's modules by name.
    pub names: Arc<[String]>,
    index: Arc<BTreeMap<String, usize>>,
    /// The module marked `@role(core)`, which every module uses (R11.6).
    pub core: Option<usize>,
    /// Each prelude name and the module it is from.
    pub prelude: Arc<BTreeMap<String, String>>,
    /// The modules prelude names are from, sorted, each once.
    prelude_modules: Arc<[String]>,
    /// The module marked `@role(prelude)`, whose `use`s every program has (R11.6).
    pub prelude_module: Option<String>,
}

/// `std_read(module)`: std's module `module` read into its forms alone. The forms carry no
/// body the declarations don't read, so an edit inside one gives an equal answer.
pub struct StdRead;
impl Query for StdRead {
    type Key = String;
    type Value = StdForms;
    const NAME: &'static str = "std_read";
    const STAGE: Topic = Topic::Parse;
    fn compute(db: &Computing<Self>, name: &String) -> Result<StdForms, DbError> {
        let StdModule(p) = db.get::<StdParsed>(name)?;
        Ok(StdForms(Arc::new(cpl_items::decls::read::read_module(
            &p.module(),
        ))))
    }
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

/// One std module's `use` lines, as `std_imports` reads them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct StdUses(pub Arc<[(String, SourceId)]>);

/// One std module's forms, as `std_read` reads them.
#[derive(Clone, PartialEq, Eq)]
pub struct StdForms(pub Arc<cpl_items::decls::read::ModuleRead>);

impl Parsed {
    fn module(&self) -> Module {
        Module {
            name: self.text.name.clone(),
            items: self.items.clone(),
            within: None,
        }
    }
    /// Its inline modules, then itself: each with the file's text, under its own name.
    fn modules(&self) -> impl Iterator<Item = (Text, Module)> + '_ {
        let inline = self.inline.iter().map(|(name, within, items)| {
            let text = self.text.named(name);
            let m = Module {
                name: name.clone(),
                items: items.clone(),
                within: Some(within.clone()),
            };
            (text, m)
        });
        inline.chain(std::iter::once((self.text.clone(), self.module())))
    }
    /// Module `name`, whose text `file` holds, read through `db`'s item queries; `None` when
    /// `db` has no `Source` for `file`.
    fn read(db: &Db, file: FileId, name: &str) -> Option<Parsed> {
        // A failed read is reported by `parse`, which asks again.
        let text = answered(db, db.input::<Source>(&file))?;
        let FileItems {
            items,
            starts,
            unread,
            inline,
        } = parse(db, file, name);
        Some(Parsed {
            text: Text::new(name, text, starts),
            items: Arc::new(items),
            unread,
            inline,
        })
    }
    /// Module `name` with no text: a program `db` lacks, or std's db refusing a file.
    fn empty(name: &str, unread: Unread) -> Parsed {
        Parsed {
            text: Text::new(name, "".into(), HashMap::new()),
            items: Arc::new(Vec::new()),
            unread,
            inline: Vec::new(),
        }
    }
}

/// The salt std's ids are hashed with (`prepare_renumbered`), unset for 0, so a test can show no
/// output depends on an id's number.
pub struct StdKeysSalt;
impl Input for StdKeysSalt {
    type Key = ();
    type Value = u64;
    const NAME: &'static str = "StdKeysSalt";
}

/// Sets `db`'s std to `texts`, by module name, the core first, its ids hashed at salt 0.
pub fn set_std(db: &Db, texts: &[(String, Arc<str>)]) -> Result<(), DbError> {
    for (name, text) in texts {
        db.set_durable::<Source>(std_file(name), text.clone())?;
    }
    db.set_durable::<StdKeysSalt>((), 0)?;
    db.set_durable::<StdModules>((), texts.iter().map(|(n, _)| n.clone()).collect())
}

/// What [`parse`] reads from one file.
struct FileItems {
    items: Items,
    /// Where each item starts in the file's text: `Text`'s lookup table, never iterated.
    starts: HashMap<ItemId, u32>,
    /// Each syntax error with its code and where it is, and the places the parser could not read.
    unread: Unread,
    /// Each inline `mod`: its module, the module it is written in, and its items.
    inline: Vec<(String, String, Arc<Items>)>,
}

/// The items of module `module`, whose text `file` holds, where each starts in the text, each
/// syntax error with its code and where it is, and the places the parser could not read. The
/// items and their ids are `db`'s `items`, `item` and `item_at` answers; this only reads.
fn parse(db: &Db, file: FileId, module: &str) -> FileItems {
    let mut out = FileItems {
        items: Vec::new(),
        starts: HashMap::new(),
        unread: (Vec::new(), Vec::new()),
        inline: Vec::new(),
    };
    let read = || -> Result<_, cpl_db::db::DbError> {
        let mut items = Vec::new();
        for id in db.get::<item_queries::Items>(&(file.clone(), module.into()))? {
            let (Some(it), Some(at)) = (db.get::<ItemOf>(&id)?, db.get::<ItemAt>(&id)?) else {
                continue;
            };
            if let Some(item) = ast::Item::cast(SyntaxNode::new_root(it.green)) {
                items.push((Item { id, item }, at));
            }
        }
        let diags = db.get::<Parse>(&file)?.map(|p| p.diagnostics);
        Ok((items, diags.unwrap_or_default()))
    };
    let (items, diags) = match read() {
        Ok(r) => r,
        Err(e) => {
            out.unread.0.push(Msg::internal(e.to_string()));
            return out;
        }
    };
    let mut starts: Vec<(ItemId, u32)> = items.iter().map(|(i, at)| (i.id.clone(), *at)).collect();
    starts.sort_by_key(|(_, at)| *at);
    for (it, _) in &items {
        out.unread
            .1
            .extend(unread(it.item.syntax()).map(|span| it.id.at(span)));
    }
    // `items` is in the order `items(FileId)` gives: an inline `mod m:` (R11.1.3), then its
    // body's items, named `m.name`, which are a module of their own.
    let mut items = items.into_iter().map(|(i, _)| i);
    let mut inline = Vec::new();
    while let Some(it) = items.next() {
        if let Some(ast::Decl::Mod(m)) = it.item.decl() {
            take_mod(&m, &mut items, module, &mut inline);
        }
        out.items.push(it);
    }
    out.inline = inline;
    let file_id = ItemId::file(file.clone(), module.into());
    // A file's place, as the item it falls in.
    let within = |span: Span| match starts.iter().rev().find(|(_, o)| *o <= span.start) {
        Some((id, o)) => id.at(Span::new(span.start - o, span.end - o)),
        None => file_id.at(span),
    };
    out.unread.0.extend(diags.iter().map(|d| {
        Msg {
            help: d.help.clone(),
            notes: d.notes.clone(),
            labels: (d.labels.iter())
                .map(|l| (within(l.span), l.message.clone()))
                .collect(),
            fixes: (d.fixes.iter())
                .map(|f| cpl_base::msg::Fix {
                    title: f.title.clone(),
                    edits: (f.edits.iter())
                        .map(|(s, t)| (within(*s), t.clone()))
                        .collect(),
                })
                .collect(),
            ..Msg::at(within(d.span), Msg::verdict(d.code, d.message.clone()))
        }
    }));
    out.starts = starts.into_iter().collect();
    out
}

/// The items of inline module `m`, written in module `at`: each next in `items`, with the
/// modules inside it after it.
fn take_mod(
    m: &ast::ModDecl,
    items: &mut impl Iterator<Item = Item>,
    at: &str,
    inline: &mut Vec<(String, String, Arc<Items>)>,
) {
    let name = m.name().map_or(String::new(), |t| t.text().to_string());
    let own = at == PROGRAM; // entry rule (R11.1.3)
    let module = match own {
        true => name,
        false => format!("{at}.{name}"),
    };
    let slot = inline.len();
    inline.push((module.clone(), at.to_string(), Arc::new(Vec::new())));
    let mut own = Vec::new();
    for _ in m.items() {
        let Some(it) = items.next() else {
            break;
        };
        if let Some(ast::Decl::Mod(inner)) = it.item.decl() {
            take_mod(&inner, items, &module, inline);
        }
        own.push(it);
    }
    inline[slot].2 = Arc::new(own);
}

/// The places in `item` the parser could not read, item-relative, leaving out the items of an
/// inline module's body, which are items of their own.
fn unread(item: &SyntaxNode) -> impl Iterator<Item = Span> {
    let mut out = Vec::new();
    let mut stack: Vec<SyntaxNode> = item.children().collect();
    while let Some(n) = stack.pop() {
        if n.kind() == NodeKind::Error {
            out.push(n.span());
        } else if n.kind() != NodeKind::Item {
            stack.extend(n.children());
        }
    }
    out.sort_by_key(|s| (s.start, s.end));
    out.into_iter()
}

/// A module `load` reached: std's, by index, or a library's, read from its file.
enum Got {
    Std(usize),
    Lib(Parsed),
}

/// `load`'s walk over `use` lines: the modules still to read, those seen, each `use` edge and
/// where it is written, the modules reached, and the names no module answers.
#[derive(Default)]
struct Walk {
    queue: VecDeque<(String, Option<SourceId>)>,
    seen: BTreeSet<String>,
    edges: Vec<(String, String, Option<SourceId>)>,
    got: Vec<Got>,
    missing: Vec<(String, Option<SourceId>)>,
}

impl Walk {
    /// An inline module is loaded with its file; what it names is loaded as the file's is.
    fn inline(&mut self, p: &Parsed) {
        self.seen.extend(p.inline.iter().map(|(m, _, _)| m.clone()));
        for (m, _, items) in &p.inline {
            for (to, _, at) in uses(items) {
                // `use a.f` names an item of the inline module `a`.
                let module = (to.rsplit_once('.'))
                    .filter(|(a, _)| !self.seen.contains(&to) && self.seen.contains(*a))
                    .map_or_else(|| to.clone(), |(a, _)| a.to_string());
                self.edges.push((m.clone(), module, Some(at.clone())));
                self.queue.push_back((to, Some(at)));
            }
        }
    }
}

/// The program in file `root` and every module it reaches from `std` and the libraries `db`'s
/// `Libraries(root)` names, each file read through `db`'s item queries, so a session's edit
/// re-parses only the file it touches. It only reads `db`: a file without a `Source` is in
/// `Loaded::missing`.
pub fn load(db: &Db, root: &FileId) -> Arc<Loaded> {
    let got = db.get::<Loads>(root).map(|LoadedOnce(l)| Some(l));
    crate::answered::answered_or(db, got, None).unwrap_or_else(|| Arc::new(load_now(db, root)))
}

/// `load(root)`: [`load`], read once per change of what it reads, however many answers of
/// one check ask for it.
pub struct Loads;
impl Query for Loads {
    type Key = FileId;
    type Value = LoadedOnce;
    const NAME: &'static str = "load";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, root: &FileId) -> Result<LoadedOnce, DbError> {
        Ok(LoadedOnce(Arc::new(load_now(db, root))))
    }
}

/// A load's modules, equal only to itself: a load made again reruns its readers, as the
/// reads they share with it would.
#[derive(Clone)]
pub struct LoadedOnce(pub Arc<Loaded>);
impl PartialEq for LoadedOnce {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.0, &o.0)
    }
}
impl Eq for LoadedOnce {}
impl cpl_base::show::Show for LoadedOnce {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("modules", self.0.modules.len());
    }
}

fn load_now(db: &Db, root: &FileId) -> Loaded {
    let mut errors = Vec::new();
    let std = db.get::<StdIndexed>(&()).unwrap_or_else(|e| {
        errors.push(Msg::internal(e.to_string()));
        StdIndex::default()
    });
    let std_modules: Vec<Arc<Parsed>> = (std.names.iter())
        .map(|n| match db.get::<StdParsed>(n) {
            Ok(StdModule(p)) => p,
            Err(e) => Arc::new(Parsed::empty(
                n,
                (vec![Msg::internal(e.to_string())], vec![]),
            )),
        })
        .collect();
    let mut missing_files: Vec<(String, PathBuf)> = Vec::new();
    let program = Parsed::read(db, root.clone(), PROGRAM).unwrap_or_else(|| {
        missing_files.push((PROGRAM.into(), PathBuf::from(root.path())));
        Parsed::empty(PROGRAM, Default::default())
    });
    let walk = walk(db, root, &std, &program, (&mut errors, &mut missing_files));
    if let Some((m, at)) = cycle(&walk.edges) {
        let text = Msg::verdict(cpl_diag::codes::UNRESOLVED_MODULE, format!("`{m}` is in an import cycle; two modules that need each other are one module (R11.2.2)"));
        errors.push(match at {
            Some(at) => Msg::at(at.clone(), text),
            None => text,
        });
    }
    assemble(std, &std_modules, program, walk, (errors, missing_files))
}

/// Walks the `use` lines from `program`, the prelude and the core to every module they reach,
/// pushing to `out` the errors it meets and the files it could not read.
fn walk(
    db: &Db,
    root: &FileId,
    std: &StdIndex,
    program: &Parsed,
    out: (&mut Vec<Msg>, &mut Vec<(String, PathBuf)>),
) -> Walk {
    let (errors, missing_files) = out;
    let lib_file = |m: &str| answered(db, db.get::<ModuleFile>(&(root.clone(), m.into())));
    // A module and, for the program's own `use` lines, where it is named.
    let mut w = Walk {
        queue: uses(&program.items)
            .map(|(m, _, at)| (m, Some(at)))
            .collect(),
        ..Walk::default()
    };
    w.inline(program);
    (w.queue).extend(std.prelude_modules.iter().map(|m| (m.clone(), None)));
    // A module std read ahead is taken from it; any other is read from its root's file.
    let exists = |m: &str| {
        std.index.contains_key(m)
            || lib_file(m).is_some_and(|f| answered(db, db.input::<Source>(&f)).is_some())
    };
    // A std module's `use` lines are its `std_imports`, which no edit off them changes.
    let std_uses = |i: usize, errors: &mut Vec<Msg>| {
        let got = db
            .get::<StdImports>(&std.names[i])
            .map(|StdUses(u)| u.to_vec());
        got.unwrap_or_else(|e| {
            errors.push(Msg::internal(e.to_string()));
            Vec::new()
        })
    };
    // The core's traits name std types (`Ord`'s `cmp` returns `std.algebra`'s `Ordering`).
    let core_uses = std.core.map(|c| std_uses(c, errors)).unwrap_or_default();
    w.queue
        .extend(core_uses.into_iter().map(|(to, _)| (to, None)));
    while let Some((m, at)) = w.queue.pop_front() {
        if !w.seen.insert(m.clone()) {
            continue;
        }
        let g = match std.index.get(&m) {
            Some(&i) => Some(Got::Std(i)),
            None => lib_file(&m).and_then(|file| {
                let p = Parsed::read(db, file.clone(), &m);
                if p.is_none() {
                    missing_files.push((m.clone(), PathBuf::from(file.path())));
                }
                p.map(Got::Lib)
            }),
        };
        let Some(g) = g else {
            // `use std.rand.Rng` is an item of `std.rand`.
            let item_of = (m.rsplit_once('.'))
                .filter(|(module, _)| exists(module) || w.seen.contains(*module))
                .map(|(module, _)| module.to_string());
            match item_of {
                Some(module) => w.queue.push_back((module, at)),
                None => w.missing.push((m, at)),
            }
            continue;
        };
        let used = match &g {
            Got::Std(i) => std_uses(*i, errors),
            Got::Lib(p) => uses(&p.items).map(|(to, _, at)| (to, at)).collect(),
        };
        for (to, at) in used {
            w.edges.push((m.clone(), to.clone(), Some(at)));
            w.queue.push_back((to, None));
        }
        if let Got::Lib(p) = &g {
            w.inline(p);
        }
        w.got.push(g);
    }
    w
}

/// The modules `walk` reached, std's first, then each library's and the program's, with
/// what each could not read and the modules no file answers.
fn assemble(
    std: StdIndex,
    std_modules: &[Arc<Parsed>],
    program: Parsed,
    walk: Walk,
    out: (Vec<Msg>, Vec<(String, PathBuf)>),
) -> Loaded {
    let (mut errors, missing_files) = out;
    let mut texts: Vec<Text> = std_modules.iter().map(|p| p.text.clone()).collect();
    let mut modules: Vec<Module> = std_modules.iter().map(|p| p.module()).collect();
    let mut seen = vec![false; modules.len()];
    if let Some(c) = std.core {
        seen[c] = true;
    }
    let mut poisoned = Vec::new();
    let mut unread = |p: &Parsed, errors: &mut Vec<Msg>| {
        errors.extend(p.unread.0.iter().cloned());
        poisoned.extend(p.unread.1.iter().cloned());
    };
    let mut libs = Vec::new();
    for g in walk.got {
        match g {
            Got::Std(i) => {
                seen[i] = true;
                unread(&std_modules[i], &mut errors);
            }
            Got::Lib(p) => {
                unread(&p, &mut errors);
                libs.push(p);
            }
        }
    }
    unread(&program, &mut errors);
    libs.push(program);
    for p in libs {
        for (t, m) in p.modules() {
            texts.push(t);
            modules.push(m);
            seen.push(true);
        }
    }
    let code = cpl_diag::codes::UNRESOLVED_MODULE;
    for (m, a) in walk.missing {
        let text = Msg::verdict(code, format!("no module `{m}`"));
        errors.push(match a {
            Some(a) => Msg::at(a, text),
            None => text,
        });
    }
    Loaded {
        modules,
        index: (texts.iter().enumerate())
            .map(|(i, t)| (t.name.clone(), i))
            .collect(),
        texts,
        seen,
        prelude: (std.prelude.iter())
            .map(|(n, m)| (n.clone(), m.clone()))
            .collect(),
        errors,
        poisoned,
        missing: missing_files,
    }
}

/// Std alone, every module of it loaded, with an empty program: what std's own bodies are
/// checked over, a group at a time, with no program to reach them (contract 03).
pub fn load_std(db: &Db) -> Loaded {
    let mut errors = Vec::new();
    let std = db.get::<StdIndexed>(&()).unwrap_or_else(|e| {
        errors.push(Msg::internal(e.to_string()));
        StdIndex::default()
    });
    let mut parsed: Vec<Arc<Parsed>> = (std.names.iter())
        .map(|n| match db.get::<StdParsed>(n) {
            Ok(StdModule(p)) => p,
            Err(e) => Arc::new(Parsed::empty(
                n,
                (vec![Msg::internal(e.to_string())], vec![]),
            )),
        })
        .collect();
    parsed.push(Arc::new(Parsed::empty(PROGRAM, Default::default())));
    let mut poisoned = Vec::new();
    for p in &parsed {
        errors.extend(p.unread.0.iter().cloned());
        poisoned.extend(p.unread.1.iter().cloned());
    }
    let texts: Vec<Text> = parsed.iter().map(|p| p.text.clone()).collect();
    Loaded {
        modules: parsed.iter().map(|p| p.module()).collect(),
        index: (texts.iter().enumerate())
            .map(|(i, t)| (t.name.clone(), i))
            .collect(),
        seen: vec![true; texts.len()],
        texts,
        prelude: (std.prelude.iter())
            .map(|(n, m)| (n.clone(), m.clone()))
            .collect(),
        errors,
        poisoned,
        missing: Vec::new(),
    }
}

/// A std module by name and size: `dump` shows its declarations.
impl cpl_base::show::Show for StdModule {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        use cpl_base::log::Val;
        out.field("name", Val::Text(self.0.text.name.to_string()));
        out.count("bytes", self.0.text.text.len());
        let inline: Vec<&str> = self.0.inline.iter().map(|(m, ..)| m.as_str()).collect();
        out.field("inline", Val::Text(format!("[{}]", inline.join(", "))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpl_items::items::Head;

    /// Reads every input at a key nobody set: how many held a value.
    struct ReadsUnset;
    impl Query for ReadsUnset {
        type Key = ();
        type Value = usize;
        const NAME: &'static str = "reads_unset";
        const STAGE: Topic = Topic::Decls;
        fn compute(db: &Computing<Self>, _: &()) -> Result<usize, DbError> {
            let nowhere = FileId::new("nowhere.cp");
            Ok([
                db.input::<Source>(&nowhere)?.is_some(),
                db.input::<crate::front::items::Libraries>(&nowhere)?
                    .is_some(),
                db.input::<StdModules>(&())?.is_some(),
                db.input::<StdKeysSalt>(&())?.is_some(),
            ]
            .into_iter()
            .filter(|&b| b)
            .count())
        }
    }

    /// An input nobody set reads the same in every revision: setting other inputs reruns
    /// nothing that read it, and setting it does.
    #[test]
    fn an_unset_input_is_stable_across_revisions() {
        let db = Db::default();
        assert_eq!(db.get::<ReadsUnset>(&()), Ok(0));
        for i in 0..3 {
            let f = FileId::new(&format!("other{i}.cp"));
            db.set::<Source>(f, format!("fn f() -> Int: {i}\n").into())
                .unwrap();
            assert_eq!(db.get::<ReadsUnset>(&()), Ok(0));
        }
        assert_eq!(db.computed().get("reads_unset"), Some(&1));
        db.set::<StdKeysSalt>((), 1).unwrap();
        assert_eq!(db.get::<ReadsUnset>(&()), Ok(1));
        assert_eq!(db.computed().get("reads_unset"), Some(&2));
    }

    fn parse_text(t: &str) -> FileItems {
        let (db, file) = (Db::default(), FileId::new(PROGRAM));
        db.set::<Source>(file.clone(), t.into()).unwrap();
        parse(&db, file, PROGRAM)
    }

    /// An item's path and the spans inside it are the same whatever is added above it; only
    /// where it starts moves.
    #[test]
    fn an_item_above_leaves_the_path_and_spans_of_those_below() {
        let below = "struct S\nimpl Show for S:\n    fn show(self) -> Str: \"s\"\n\nfn g() -> Int:\n    let x = 2\n    x\n";
        let above = format!("fn f() -> Int: 1\n\n{below}");
        let items = |t: &str| {
            let FileItems { items, starts, .. } = parse_text(t);
            (items.into_iter())
                .filter(|i| &*i.id.name != "f")
                .map(|i| {
                    let at = starts[&i.id];
                    (i, at)
                })
                .collect::<Vec<_>>()
        };
        let (a, b) = (items(below), items(&above));
        assert_eq!(a.len(), 3);
        assert_eq!(&*a[1].0.id.name, "impl Show for S");
        for ((x, xs), (y, ys)) in a.iter().zip(&b) {
            assert_eq!(x.id, y.id);
            assert_eq!(x.item.syntax().green(), y.item.syntax().green());
            assert_eq!(xs + 18, *ys);
        }
    }

    /// A module's items are the same answer after an edit inside a body or a line added above.
    #[test]
    fn a_body_edit_or_a_line_above_leaves_the_items_equal() {
        let heads = |t: &str| {
            let m = Module {
                name: PROGRAM.into(),
                items: Arc::new(parse_text(t).items),
                within: None,
            };
            cpl_items::items::items(&m)
        };
        let src = "struct S\npub fn answer() -> Int:\n    let x = 2\n    x\nprint(answer())\n";
        let a = heads(src);
        assert_eq!(heads(&src.replace("2", "3")), a);
        assert_eq!(heads(&format!("\n\n{src}")), a);
        let exports: Vec<Vec<&str>> = a.iter().map(|h| h.exports().collect()).collect();
        assert_eq!(exports, [vec![], vec!["answer"], vec![]]);
        let two = heads("pub fn f() -> Int = 1\nfn g() -> Int = 2\n");
        let all: Vec<&str> = two.iter().flat_map(Head::exports).collect();
        assert_eq!(all, ["f"]);
    }
}
