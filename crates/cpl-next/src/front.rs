//! The driver's half of contract 1: the queries that read and parse each module, std's
//! per-module and per-group answers, and `load`, which finds the modules a program needs. The
//! data they make, and every rule they apply, are `cpl_next_decls::modules`'.
pub mod host;
pub mod items;
pub mod queries;

use cpl_diag::Span;
use cpl_next_base::ids::FileId;
use cpl_next_base::ids::{ItemId, SourceId};
use cpl_next_db::db::{Db, DbError, Input, Query, Shared};
use cpl_next_decls::decls::Role;
use cpl_next_decls::diag::Msg;
use cpl_next_decls::modules::*;
use cpl_next_syntax::ast::{self, AstNode};
use cpl_next_syntax::{NodeKind, SyntaxNode};
use items::{self as item_queries, ItemAt, ItemOf, ModuleFile, Parse, Source};
use std::collections::{HashMap, HashSet, VecDeque};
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
    fn compute(db: &Db, name: &String) -> Result<StdModule, DbError> {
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

/// Std's modules by name, the core first: each one's text is the `Source` of its `std_file`.
pub struct StdModules;
impl Input for StdModules {
    type Key = ();
    type Value = Arc<[String]>;
}

/// `std_index()`: where each std module is in `StdModules`, and what the core and prelude
/// modules say of every program. It reads each module's `use` lines and role, so an edit
/// inside a body leaves it equal.
pub struct StdIndexed;
impl Query for StdIndexed {
    type Key = ();
    type Value = StdIndex;
    const NAME: &'static str = "std_index";
    fn compute(db: &Db, _: &()) -> Result<StdIndex, DbError> {
        let names = db.input::<StdModules>(&())?.unwrap_or_default();
        // Each module is parsed alone, so they are parsed side by side first.
        std::thread::scope(|scope| {
            for n in names.iter() {
                scope.spawn(move || db.get::<StdParsed>(n));
            }
        });
        let modules = (names.iter())
            .map(|n| db.get::<StdParsed>(n).map(|StdModule(p)| p))
            .collect::<Result<Vec<_>, _>>()?;
        let marked = |r| (modules.iter()).position(|p| module_role(&p.items) == Some(r));
        let mut prelude = HashMap::new();
        if let Some(p) = marked(Role::Prelude).map(|i| &modules[i]) {
            for (module, u, _) in uses(&p.items) {
                for n in u.names().iter().flat_map(ast::UseNames::names) {
                    prelude.insert(n.text().to_string(), module.clone());
                }
            }
        }
        let core = marked(Role::Core);
        Ok(StdIndex {
            index: (names.iter().enumerate())
                .map(|(i, n)| (n.clone(), i))
                .collect(),
            prelude_module: marked(Role::Prelude).map(|i| names[i].clone()),
            names,
            core,
            prelude,
        })
    }
}

/// What `std_index` says.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct StdIndex {
    /// The core first, then std's modules by name.
    pub names: Arc<[String]>,
    index: HashMap<String, usize>,
    /// The module marked `@role(core)`, which every module uses (R11.6).
    pub core: Option<usize>,
    /// Each prelude name and the module it is from.
    pub prelude: HashMap<String, String>,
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
    fn compute(db: &Db, name: &String) -> Result<StdForms, DbError> {
        let StdModule(p) = db.get::<StdParsed>(name)?;
        Ok(StdForms(Arc::new(
            cpl_next_decls::decls::read::read_module(&p.module()),
        )))
    }
}

/// `std_imports(module)`: each `use` line of std's module `module`, as the path it names and
/// where. It reads only `use` lines, so an edit anywhere else gives an equal answer.
pub struct StdImports;
impl Query for StdImports {
    type Key = String;
    type Value = StdUses;
    const NAME: &'static str = "std_imports";
    fn compute(db: &Db, name: &String) -> Result<StdUses, DbError> {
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
pub struct StdForms(pub Arc<cpl_next_decls::decls::read::ModuleRead>);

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
        let text = db.input::<Source>(&file).unwrap_or_default()?;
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

/// `std_decls()`: std's declarations, prepared from every module's `std_read` in one pass.
pub struct StdDecls;
impl Query for StdDecls {
    type Key = ();
    type Value = Shared<cpl_next_decls::decls::Prepared>;
    const NAME: &'static str = "std_decls";
    fn compute(db: &Db, _: &()) -> Result<Shared<cpl_next_decls::decls::Prepared>, DbError> {
        let (mods, reads, records) = std_reads(db)?;
        let salt = db.input::<StdKeysSalt>(&())?.unwrap_or(0);
        Ok(Shared(Arc::new(cpl_next_decls::decls::read::prepare_read(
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
    type Value = Shared<cpl_next_decls::decls::Prepared>;
    const NAME: &'static str = "std_group";
    fn compute(db: &Db, c: &usize) -> Result<Shared<cpl_next_decls::decls::Prepared>, DbError> {
        Ok(Shared(Arc::new(cpl_next_decls::decls::prepare_group(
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
    fn compute(db: &Db, name: &String) -> Result<StdFixed, DbError> {
        let StdModule(p) = db.get::<StdParsed>(name)?;
        Ok(StdFixed(
            cpl_next_decls::records::variadic_fns(&p.module()).into(),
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
    fn compute(db: &Db, name: &String) -> Result<StdWritten, DbError> {
        let names = db.get::<StdIndexed>(&())?.names;
        let fns = (names.iter())
            .map(|n| db.get::<StdVariadics>(n).map(|StdFixed(f)| f))
            .collect::<Result<Vec<_>, _>>()?;
        let variadics: Vec<_> = fns.iter().flat_map(|f| f.iter().cloned()).collect();
        let StdModule(p) = db.get::<StdParsed>(name)?;
        let m = p.module();
        Ok(StdWritten(Arc::new(cpl_next_decls::records::written(
            std::slice::from_ref(&m),
            &variadics,
        ))))
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct StdWritten(pub Arc<cpl_next_decls::records::Written>);

/// `db` as what making std's declarations reads.
#[cfg(test)]
pub(crate) struct DbStd<'a>(pub &'a Db);
#[cfg(test)]
impl cpl_next_decls::decls::StdInputs for DbStd<'_> {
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
    fn group(&self, c: usize) -> Result<Arc<cpl_next_decls::decls::Prepared>, DbError> {
        Ok(self.0.get::<StdGroupDecls>(&c)?.0)
    }
}

/// Each std module of `db` and its `std_read`, in `StdModules` order.
pub(crate) fn std_reads(db: &Db) -> Result<StdReads, DbError> {
    let names = db.get::<StdIndexed>(&())?.names;
    // Each module is read alone, so they are read side by side first.
    std::thread::scope(|scope| {
        for n in names.iter() {
            scope.spawn(move || (db.get::<StdRead>(n), db.get::<StdRecords>(n)));
        }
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
    fn compute(db: &Db, _: &()) -> Result<Arc<[StdComponent]>, DbError> {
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

/// The salt std's ids are hashed with (`prepare_renumbered`), unset for 0, so a test can show no
/// output depends on an id's number.
pub struct StdKeysSalt;
impl Input for StdKeysSalt {
    type Key = ();
    type Value = u64;
}

/// Sets `db`'s std to `texts`, by module name, the core first.
pub fn set_std(db: &Db, texts: &[(String, Arc<str>)]) -> Result<(), DbError> {
    for (name, text) in texts {
        db.set::<Source>(std_file(name), text.clone())?;
    }
    db.set::<StdModules>((), texts.iter().map(|(n, _)| n.clone()).collect())
}

/// What [`parse`] reads from one file.
struct FileItems {
    items: Items,
    /// Where each item starts in the file's text.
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
    let read = || -> Result<_, cpl_next_db::db::DbError> {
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
        let inner = it.item.decl().and_then(|d| match d {
            ast::Decl::Mod(m) => Some(m),
            _ => None,
        });
        if let Some(m) = inner {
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
            fixes: (d.fixes.iter())
                .map(|f| cpl_next_base::msg::Fix {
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
        match n.kind() {
            NodeKind::Item => {}
            NodeKind::Error => out.push(n.span()),
            _ => stack.extend(n.children()),
        }
    }
    out.sort_by_key(|s| (s.start, s.end));
    out.into_iter()
}

/// The program in file `root` and every module it reaches from `std` and the libraries `db`'s
/// `Libraries(root)` names, each file read through `db`'s item queries, so a session's edit
/// re-parses only the file it touches. It only reads `db`: a file without a `Source` is in
/// `Loaded::missing`.
pub fn load(db: &Db, root: &FileId) -> Loaded {
    enum Got {
        Std(usize),
        Lib(Parsed),
    }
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
    let prelude = std.prelude.clone();
    let mut missing_files: Vec<(String, PathBuf)> = Vec::new();
    let program = Parsed::read(db, root.clone(), PROGRAM).unwrap_or_else(|| {
        missing_files.push((PROGRAM.into(), PathBuf::from(root.path())));
        Parsed::empty(PROGRAM, Default::default())
    });
    let lib_file = |m: &str| {
        db.get::<ModuleFile>(&(root.clone(), m.into()))
            .ok()
            .flatten()
    };
    // A module and, for the program's own `use` lines, where it is named.
    let mut queue: VecDeque<(String, Option<SourceId>)> = uses(&program.items)
        .map(|(m, _, at)| (m, Some(at)))
        .collect();
    let mut seen = HashSet::new();
    // A module and another its `use` lines name, and where.
    let mut edges: Vec<(String, String, Option<SourceId>)> = Vec::new();
    // An inline module is loaded with its file; what it names is loaded as the file's is.
    let inline =
        |p: &Parsed, queue: &mut VecDeque<_>, edges: &mut Vec<_>, seen: &mut HashSet<String>| {
            seen.extend(p.inline.iter().map(|(m, _, _)| m.clone()));
            for (m, _, items) in &p.inline {
                for (to, _, at) in uses(items) {
                    // `use a.f` names an item of the inline module `a`.
                    let module = match to.rsplit_once('.') {
                        Some((a, _)) if !seen.contains(&to) && seen.contains(a) => a.to_string(),
                        _ => to.clone(),
                    };
                    edges.push((m.clone(), module, Some(at.clone())));
                    queue.push_back((to, Some(at)));
                }
            }
        };
    inline(&program, &mut queue, &mut edges, &mut seen);
    let mut from_prelude: Vec<&String> = prelude.values().collect();
    from_prelude.sort();
    from_prelude.dedup();
    queue.extend(from_prelude.into_iter().map(|m| (m.clone(), None)));
    // A module std read ahead is taken from it; any other is read from its root's file.
    let exists = |m: &str| {
        std.index.contains_key(m)
            || lib_file(m).is_some_and(|f| matches!(db.input::<Source>(&f), Ok(Some(_))))
    };
    let mut got: Vec<Got> = Vec::new();
    let mut missing: Vec<(String, Option<SourceId>)> = Vec::new();
    // A std module's `use` lines are its `std_imports`, which no edit off them changes.
    let std_uses = |i: usize| {
        db.get::<StdImports>(&std.names[i])
            .map(|StdUses(u)| u.to_vec())
    };
    // The core's traits name std types (`Ord`'s `cmp` returns `std.algebra`'s `Ordering`).
    let core_uses = std.core.map(std_uses).unwrap_or(Ok(Vec::new()));
    let core_uses = core_uses.unwrap_or_else(|e| {
        errors.push(Msg::internal(e.to_string()));
        Vec::new()
    });
    queue.extend(core_uses.into_iter().map(|(to, _)| (to, None)));
    while let Some((m, at)) = queue.pop_front() {
        if !seen.insert(m.clone()) {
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
            match m.rsplit_once('.') {
                Some((module, _)) if exists(module) || seen.contains(module) => {
                    queue.push_back((module.to_string(), at))
                }
                _ => missing.push((m, at)),
            }
            continue;
        };
        let used = match &g {
            Got::Std(i) => std_uses(*i).unwrap_or_else(|e| {
                errors.push(Msg::internal(e.to_string()));
                Vec::new()
            }),
            Got::Lib(p) => uses(&p.items).map(|(to, _, at)| (to, at)).collect(),
        };
        for (to, at) in used {
            edges.push((m.clone(), to.clone(), Some(at)));
            queue.push_back((to, None));
        }
        if let Got::Lib(p) = &g {
            inline(p, &mut queue, &mut edges, &mut seen);
        }
        got.push(g);
    }
    if let Some((m, at)) = cycle(&edges) {
        let text = Msg::verdict(cpl_diag::codes::UNRESOLVED_MODULE, format!("`{m}` is in an import cycle; two modules that need each other are one module (R11.2.2)"));
        errors.push(match at {
            Some(at) => Msg::at(at.clone(), text),
            None => text,
        });
    }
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
    for g in got {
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
    for (m, a) in missing {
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
        prelude,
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
        prelude: std.prelude.clone(),
        errors,
        poisoned,
        missing: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpl_next_decls::items::Head;

    /// Reads every input at a key nobody set: how many held a value.
    struct ReadsUnset;
    impl Query for ReadsUnset {
        type Key = ();
        type Value = usize;
        const NAME: &'static str = "reads_unset";
        fn compute(db: &Db, _: &()) -> Result<usize, DbError> {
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
            cpl_next_decls::items::items(&m)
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
