//! The item queries (handbook/design/next/incremental.md): a file's text is parsed once and cut
//! into its top-level items, each keyed by an `ItemId` (module path, name, and which item of
//! that name it is). `item(ItemId)` is the item's green node and the hash of its text, with no
//! offsets in either, so an edit to one item changes only that item's answer; where the item
//! sits in its file is `item_at(ItemId)`, the only answer a line added above it changes, with
//! `spans(ItemId)`, where each of its node ids lies.
use cpl_base::ids::FileId;
use cpl_base::ids::ItemId;
use cpl_base::log::Topic;
use cpl_db::db::{Computing, Db, DbError, Input, Query};
use cpl_diag::{Diagnostic, Span};
use cpl_syntax::ast::{self, AstNode};
use cpl_syntax::{GreenNode, SyntaxNode};
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;

/// A file's text, as the snapshot holds it.
pub struct Source;
impl Input for Source {
    type Key = FileId;
    type Value = Arc<str>;
    const NAME: &'static str = "Source";
}

/// The libraries root file `root` reads beside std: each `[libs]` name of the `cp.toml` at or
/// above it and the directory it names, a nearer one first.
pub struct Libraries;
impl Input for Libraries {
    type Key = FileId;
    type Value = Arc<[(Arc<str>, PathBuf)]>;
    const NAME: &'static str = "Libraries";
}

/// The extension of a source file.
pub use cpl_items::modules::SOURCE_EXT;

/// `module_file(root, module)`: the file root file `root` reads library module `module` from:
/// `kit.m` is `m.cp` in the directory its `[libs]` call `kit`. Whether the file is there is
/// `Source`'s answer, not this one's.
pub struct ModuleFile;
impl Query for ModuleFile {
    type Key = (FileId, Arc<str>);
    type Value = Option<FileId>;
    const NAME: &'static str = "module_file";
    const STAGE: Topic = Topic::Parse;
    fn compute(db: &Computing<Self>, (root, module): &Self::Key) -> Result<Self::Value, DbError> {
        let Some((lib, rest)) = module.split_once('.') else {
            return Ok(None);
        };
        let libs = db.input::<Libraries>(root)?.unwrap_or_default();
        Ok((libs.iter().find(|(n, _)| &**n == lib)).map(|(_, dir)| {
            let path = dir.join(format!("{}.{SOURCE_EXT}", rest.replace('.', "/")));
            FileId::new(&path.display().to_string())
        }))
    }
}

/// The name an item's id carries: what it declares, an operator fn's operator, an impl's head
/// (`impl Ord for Pair`), or none for a block of top-level statements.
fn item_name(item: &ast::Item) -> String {
    if let Some(t) = item.name() {
        return t.text().to_string();
    }
    let words = |n: &SyntaxNode| n.text().split_whitespace().collect::<Vec<_>>().join(" ");
    match item.decl() {
        Some(ast::Decl::Impl(d)) => match (d.trait_ref(), d.self_ty()) {
            (Some(t), Some(s)) => format!("impl {} for {}", words(t.syntax()), words(s.syntax())),
            (None, Some(s)) => format!("impl {}", words(s.syntax())),
            _ => "impl".to_string(),
        },
        Some(ast::Decl::Fn(f)) => {
            (f.op_name().and_then(|o| o.op())).map_or_else(String::new, |t| t.text().to_string())
        }
        _ => String::new(),
    }
}

/// Each item of `items` with its id, and after an inline `mod m:` the items of its body, named
/// `m.name`, as their own items of the file. Items of one name are told apart by how many of
/// that name come before them.
fn flatten(
    items: impl Iterator<Item = ast::Item>,
    (file, module): &(FileId, Arc<str>),
    path: &str,
    nths: &mut BTreeMap<Arc<str>, u32>,
    out: &mut Vec<(ItemId, SyntaxNode)>,
) {
    for it in items {
        let name: Arc<str> = match path {
            "" => item_name(&it).into(),
            p => format!("{p}.{}", item_name(&it)).into(),
        };
        let nth = nths.entry(name.clone()).or_default();
        let id = ItemId {
            module: module.clone(),
            name: name.clone(),
            nth: *nth,
            file: file.clone(),
        };
        *nth += 1;
        out.push((id, it.syntax().clone()));
        if let Some(ast::Decl::Mod(m)) = it.decl() {
            flatten(m.items(), &(file.clone(), module.clone()), &name, nths, out);
        }
    }
}

/// A file's syntax: its green tree and what was wrong with its text, in file positions.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Parsed {
    pub green: GreenNode,
    pub diagnostics: Arc<[Diagnostic]>,
}

/// `parse(FileId)`: the file's green tree and its syntax errors.
pub struct Parse;
impl Query for Parse {
    type Key = FileId;
    type Value = Option<Parsed>;
    const NAME: &'static str = "parse";
    const STAGE: Topic = Topic::Parse;
    fn compute(db: &Computing<Self>, file: &FileId) -> Result<Self::Value, DbError> {
        let text = db.input::<Source>(file)?;
        Ok(text.map(|t| {
            let file = cpl_syntax::parse(&t);
            Parsed {
                green: file.root.green().clone(),
                diagnostics: file.diagnostics.into(),
            }
        }))
    }
}

/// The items of file `of.0` read as module `of.1`, each with its id, in file order.
fn item_nodes(db: &Db, of: &(FileId, Arc<str>)) -> Result<Vec<(ItemId, SyntaxNode)>, DbError> {
    let Some(Parsed { green, .. }) = db.get::<Parse>(&of.0)? else {
        return Ok(Vec::new());
    };
    let root = SyntaxNode::new_root(green);
    let mut out = Vec::new();
    flatten(
        root.children().filter_map(ast::Item::cast),
        of,
        "",
        &mut BTreeMap::new(),
        &mut out,
    );
    Ok(out)
}

/// A file's items cut once: each one's id, green node and start, in file order, and where
/// each id is among them.
#[derive(Clone, Debug)]
pub struct FileNodes {
    nodes: Arc<[(ItemId, GreenNode, u32)]>,
    index: Arc<BTreeMap<ItemId, usize>>,
}

impl FileNodes {
    /// Each item's id, in file order.
    pub fn ids(&self) -> impl Iterator<Item = &ItemId> {
        self.nodes.iter().map(|(id, ..)| id)
    }
}

impl PartialEq for FileNodes {
    fn eq(&self, other: &Self) -> bool {
        self.nodes == other.nodes
    }
}
impl Eq for FileNodes {}

/// `item_nodes(FileId, module)`: the file's items, cut once, so `item` and `item_at` each find
/// one item by its id without cutting the file again.
pub struct ItemNodes;
impl Query for ItemNodes {
    type Key = (FileId, Arc<str>);
    type Value = FileNodes;
    const NAME: &'static str = "item_nodes";
    const STAGE: Topic = Topic::Parse;
    fn compute(db: &Computing<Self>, of: &Self::Key) -> Result<Self::Value, DbError> {
        let nodes: Arc<[_]> = (item_nodes(db, of)?.into_iter())
            .map(|(id, n)| (id, n.green().clone(), n.span().start))
            .collect();
        let index = (nodes.iter().enumerate())
            .map(|(k, (id, ..))| (id.clone(), k))
            .collect();
        Ok(FileNodes {
            nodes,
            index: Arc::new(index),
        })
    }
}

/// `items(FileId, module)`: each item's id, in file order, of the file read as the module. One
/// file a session reads as two modules (a program, and a library another program uses) is
/// two modules' items.
pub struct Items;
impl Query for Items {
    type Key = (FileId, Arc<str>);
    type Value = Vec<ItemId>;
    const NAME: &'static str = "items";
    const STAGE: Topic = Topic::Parse;
    fn compute(db: &Computing<Self>, of: &Self::Key) -> Result<Self::Value, DbError> {
        Ok((db.get::<ItemNodes>(of)?.nodes.iter())
            .map(|(id, ..)| id.clone())
            .collect())
    }
}

/// `dividers(FileId, module)`: each item's id in file order, with whether an `@!multitest` heads
/// it: what the top level reads of the file's order, cut off by value, so an edit inside an
/// item reruns no top level (items.md I6).
pub struct Dividers;
impl Query for Dividers {
    type Key = (FileId, Arc<str>);
    type Value = Vec<(ItemId, bool)>;
    const NAME: &'static str = "dividers";
    const STAGE: Topic = Topic::Parse;
    fn compute(db: &Computing<Self>, of: &Self::Key) -> Result<Self::Value, DbError> {
        Ok((db.get::<ItemNodes>(of)?.nodes.iter())
            .map(|(id, green, _)| {
                let item = ast::Item::cast(SyntaxNode::new_root(green.clone()));
                (id.clone(), item.is_some_and(|i| i.multitest().is_some()))
            })
            .collect())
    }
}

/// One item's syntax, offset-free.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Item {
    pub green: GreenNode,
    /// The hash of the item's text: what a stored answer for it is keyed by.
    pub hash: u64,
}

/// `id`'s node and start, if its file holds it.
fn node(db: &Db, id: &ItemId) -> Result<Option<(GreenNode, u32)>, DbError> {
    let file = db.get::<ItemNodes>(&(id.file.clone(), id.module.clone()))?;
    let found = file.index.get(id).map(|&k| &file.nodes[k]);
    Ok(found.map(|(_, n, at)| (n.clone(), *at)))
}

/// `item(ItemId)`: the item's green node and its text's hash.
pub struct ItemOf;
impl Query for ItemOf {
    type Key = ItemId;
    type Value = Option<Item>;
    const NAME: &'static str = "item";
    const STAGE: Topic = Topic::Parse;
    fn compute(db: &Computing<Self>, id: &ItemId) -> Result<Self::Value, DbError> {
        Ok(node(db, id)?.map(|(green, _)| {
            let mut h = cpl_base::ids::StableHasher::new(0);
            SyntaxNode::new_root(green.clone()).text().hash(&mut h);
            Item {
                green,
                hash: h.finish(),
            }
        }))
    }
}

/// `item_at(ItemId)`: the byte the item starts at in its file, which the item's spans count
/// from.
pub struct ItemAt;
impl Query for ItemAt {
    type Key = ItemId;
    type Value = Option<u32>;
    const NAME: &'static str = "item_at";
    const STAGE: Topic = Topic::Parse;
    fn compute(db: &Computing<Self>, id: &ItemId) -> Result<Self::Value, DbError> {
        Ok(node(db, id)?.map(|(_, at)| at))
    }
}

/// `spans(ItemId)`: where each of the item's node ids lies in its file, in id order. A fact
/// keyed by node id finds its text here, so a line added above the item changes this answer and
/// no fact (check.md 3).
pub struct ItemSpans;
impl Query for ItemSpans {
    type Key = ItemId;
    type Value = Option<Arc<[Span]>>;
    const NAME: &'static str = "spans";
    const STAGE: Topic = Topic::Parse;
    fn compute(db: &Computing<Self>, id: &ItemId) -> Result<Self::Value, DbError> {
        let (Some(it), Some(at)) = (db.get::<ItemOf>(id)?, db.get::<ItemAt>(id)?) else {
            return Ok(None);
        };
        let spans = SyntaxNode::new_root(it.green).id_spans().into_iter();
        Ok(Some(
            spans.map(|s| Span::new(s.start + at, s.end + at)).collect(),
        ))
    }
}

/// `names(ItemId)`: each declaration name the item writes, relative to its start, and the
/// declaration it names (editor/resolution.md §1).
pub struct ItemNames;
impl Query for ItemNames {
    type Key = ItemId;
    type Value = Arc<[cpl_items::names::Named]>;
    const NAME: &'static str = "names";
    const STAGE: Topic = Topic::Parse;
    fn compute(db: &Computing<Self>, id: &ItemId) -> Result<Self::Value, DbError> {
        let Some(it) = db.get::<ItemOf>(id)? else {
            return Ok(Arc::from([]));
        };
        let item = ast::Item::cast(SyntaxNode::new_root(it.green));
        Ok(item
            .map_or_else(Vec::new, |i| cpl_items::names::names(id, &i))
            .into())
    }
}

/// `resolve(ItemId)`: what the item's text decides of its names with no types (check.md §3).
pub struct Resolve;
impl Query for Resolve {
    type Key = ItemId;
    type Value = Arc<cpl_check::NameFacts>;
    const NAME: &'static str = "resolve";
    const STAGE: Topic = Topic::Check;
    fn compute(db: &Computing<Self>, id: &ItemId) -> Result<Self::Value, DbError> {
        let facts = db
            .get::<ItemOf>(id)?
            .map(|it| cpl_check::NameFacts::of(&SyntaxNode::new_root(it.green)));
        Ok(Arc::new(facts.unwrap_or_default()))
    }
}

/// `line_starts(FileId)`: where each line of the file starts, so a line is found by search.
pub struct LineStarts;
impl Query for LineStarts {
    type Key = FileId;
    type Value = Arc<[u32]>;
    const NAME: &'static str = "line_starts";
    const STAGE: Topic = Topic::Parse;
    fn compute(db: &Computing<Self>, file: &FileId) -> Result<Self::Value, DbError> {
        let text = db.input::<Source>(file)?.unwrap_or_default();
        let after = text.match_indices('\n').map(|(i, _)| i as u32 + 1);
        Ok(std::iter::once(0).chain(after).collect())
    }
}

/// `item_line(ItemId)`: the 1-based line the item starts on. Only a line added or removed above
/// the item changes it, so an answer that names lines reads it and not the file's text.
pub struct ItemLine;
impl Query for ItemLine {
    type Key = ItemId;
    type Value = Option<u32>;
    const NAME: &'static str = "item_line";
    const STAGE: Topic = Topic::Parse;
    fn compute(db: &Computing<Self>, id: &ItemId) -> Result<Self::Value, DbError> {
        let Some(at) = db.get::<ItemAt>(id)? else {
            return Ok(None);
        };
        let starts = db.get::<LineStarts>(&id.file)?;
        Ok(Some(starts.partition_point(|s| *s <= at) as u32))
    }
}

#[cfg(test)]
mod tests;
