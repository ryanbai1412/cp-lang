//! Contract 1: snapshot -> modules. Finds the modules a program needs. Each keeps its own text,
//! and each of its items has a path (`ItemId`), so a place is an item and a span inside it.
//!
//! A module is loaded when a name from it can be meant: one the program's `use` lines name,
//! one the prelude names (R11.3), or one a loaded module's own `use` lines name. A method
//! resolves on its receiver's type, wherever the program spells it (R11.3.4). Libraries get
//! no prelude (R11.3.1).
use crate::decls::Role;
use crate::diag::Msg;
use cpl_diag::Span;
use cpl_next_base::ids::FileId;
use cpl_next_base::ids::{ItemId, SourceId};
use cpl_next_syntax::ast::{self, AstNode};

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// An item as the parser split it: its path and its syntax, rooted at the item so that its
/// spans count from the item's start.
pub struct Item {
    pub id: ItemId,
    pub item: ast::Item,
}

pub type Items = Vec<Item>;
/// Each syntax error with its code and where it is, and the places the parser could not read.
pub type Unread = (Vec<Msg>, Vec<SourceId>);

#[derive(Clone)]
pub struct Module {
    pub name: String,
    pub items: Arc<Items>,
    /// The module an inline `mod name:` sits in (R11.1.3).
    pub within: Option<String>,
}

/// A module's text, and where each of its items starts in it.
#[derive(Clone)]
pub struct Text {
    pub name: String,
    pub text: Arc<str>,
    /// Where each of its lines starts in `text`.
    lines: Arc<[u32]>,
    starts: Arc<HashMap<ItemId, u32>>,
}

impl Text {
    pub fn new(name: &str, text: Arc<str>, starts: HashMap<ItemId, u32>) -> Text {
        let lines = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i as u32 + 1))
            .collect();
        Text {
            name: name.to_string(),
            text,
            lines,
            starts: Arc::new(starts),
        }
    }
    /// The same text under another module's name: an inline `mod`'s.
    pub fn named(&self, name: &str) -> Text {
        Text {
            name: name.to_string(),
            ..self.clone()
        }
    }
    /// The 1-based line and column of `pos`.
    pub fn line_col(&self, pos: u32) -> (u32, u32) {
        let line = self.lines.partition_point(|s| *s <= pos);
        (line as u32, pos - self.lines[line - 1] + 1)
    }
    /// `at`'s span in this text.
    pub fn span(&self, at: &SourceId) -> Span {
        let start = self.starts.get(&at.item).copied().unwrap_or(0);
        Span::new(start + at.span.start, start + at.span.end)
    }

    /// Byte `pos` of the text, from the start of the last item that starts at or before it.
    pub fn at_offset(&self, pos: u32) -> Option<SourceId> {
        let (id, start) = (self.starts.iter())
            .filter(|(_, start)| **start <= pos)
            .max_by_key(|(id, start)| (**start, id.name.clone(), id.nth))?;
        Some(id.at(Span::new(pos - start, pos - start)))
    }
}

pub type StdReads = (
    Vec<Module>,
    Vec<Arc<crate::decls::read::ModuleRead>>,
    Vec<Arc<crate::records::Written>>,
);
/// One group of [`StdComponents`]: its modules by place, and the groups it imports.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StdComponent {
    pub modules: Vec<usize>,
    pub imports: Vec<usize>,
}

/// The cycles of `edges` (module to the modules it reads), imports first.
pub fn components(edges: &[Vec<usize>]) -> Vec<StdComponent> {
    let n = edges.len();
    let mut reach = vec![vec![false; n]; n];
    for (i, e) in edges.iter().enumerate() {
        reach[i][i] = true;
        let mut todo = e.clone();
        while let Some(j) = todo.pop() {
            if !std::mem::replace(&mut reach[i][j], true) {
                todo.extend(&edges[j]);
            }
        }
    }
    let group: Vec<usize> = (0..n)
        .map(|i| (0..n).find(|&j| reach[i][j] && reach[j][i]).unwrap_or(i))
        .collect();
    // A group reads only groups reaching fewer modules than it does, so this order is
    // imports first.
    let mut firsts: Vec<usize> = (0..n).filter(|&i| group[i] == i).collect();
    firsts.sort_by_key(|&g| (reach[g].iter().filter(|&&r| r).count(), g));
    let mut out: Vec<StdComponent> = Vec::new();
    let mut at: HashMap<usize, usize> = HashMap::new();
    for g in firsts {
        let modules: Vec<usize> = (0..n).filter(|&j| group[j] == g).collect();
        let mut imports: Vec<usize> = (modules.iter().flat_map(|&j| &edges[j]))
            .filter(|&&e| group[e] != g)
            .map(|e| at[&group[*e]])
            .collect();
        imports.sort_unstable();
        imports.dedup();
        at.insert(g, out.len());
        out.push(StdComponent { modules, imports });
    }
    out
}

pub struct Loaded {
    /// Each module's text, in the order of `modules`.
    pub texts: Vec<Text>,
    /// The core first, then every std module, the program's libraries, and the program last.
    pub modules: Vec<Module>,
    /// Per module, whether the program loads it.
    pub seen: Vec<bool>,
    /// Each prelude name and the module it is from.
    pub prelude: HashMap<String, String>,
    pub errors: Vec<Msg>,
    /// What the parser could not read: no later layer reports inside these (contract 3).
    pub poisoned: Vec<SourceId>,
    /// Each module whose file the db has no `Source` for, and that file. Loading treats it as
    /// absent; the caller reads the files it can, sets their `Source` and loads again.
    pub missing: Vec<(String, PathBuf)>,
    /// Each module's place in `texts`.
    pub index: HashMap<String, usize>,
}

impl Loaded {
    /// The text of the module `at` is in.
    pub fn text_of(&self, at: &SourceId) -> &Text {
        let i = self.index.get(&*at.item.module).copied();
        &self.texts[i.unwrap_or(0)]
    }
    /// The source text `at` covers.
    pub fn text(&self, at: &SourceId) -> &str {
        let (t, s) = (self.text_of(at), self.text_of(at).span(at));
        t.text
            .get(s.start as usize..s.end.max(s.start) as usize)
            .unwrap_or("")
    }
    /// The program's text.
    pub fn program(&self) -> &str {
        &self.texts[self.index[PROGRAM]].text
    }
    /// The program's 1-based line `at` is on; 0 outside the program.
    pub fn program_line(&self, at: &SourceId) -> u32 {
        let own = &*at.item.module == PROGRAM; // entry rule (Rtrace.1)
        match own {
            true => {
                (self.text_of(at))
                    .line_col(self.text_of(at).span(at).start)
                    .0
            }
            false => 0,
        }
    }
}

pub use cpl_next_base::ids::PROGRAM;

/// Where each library's modules are: std's directory, then the roots the nearest `cp.toml` at
/// or above the program names under `[libs]` (R11.2.1). Std is a root like the others; a `Std`
/// holds its modules read ahead of any program, and a module it lacks is read from std's root.
pub struct Roots(Vec<(String, PathBuf)>);

/// The name of the library root std (R11.2.1): `std.graph` is module `graph` of it.
pub const STD: &str = "std";

/// Std's texts as this binary was built with them, by module name, sorted: `build.rs` embeds
/// every module of the source tree's `std/`, so no run reads a std directory it isn't given.
const BUILT_STD: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/std_texts.rs"));

/// Std's texts by module name, each the `Source` of its `std_file`: those in the directory `dir`
/// a host names, read now, or with none, the ones this binary carries.
pub fn std_texts(dir: Option<&Path>) -> Vec<(String, Arc<str>)> {
    let Some(dir) = dir else {
        return BUILT_STD
            .iter()
            .map(|(m, t)| (m.to_string(), Arc::from(*t)))
            .collect();
    };
    let mut files = read_dir_modules(dir);
    files.sort();
    files.into_iter().map(|(m, t)| (m, Arc::from(t))).collect()
}

/// The std this binary carries, as `scripts/next_std_hash.py` hashes a checkout's `std/`:
/// FNV-1a 64 over each module's name and text, each ended by a NUL, in name order. A script
/// that measures a checkout refuses a binary whose hash isn't that checkout's.
pub fn built_std_hash() -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for (m, t) in BUILT_STD {
        for b in m.bytes().chain([0]).chain(t.bytes()).chain([0]) {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

/// The file std module `name`'s text is the `Source` of.
pub fn std_file(name: &str) -> FileId {
    FileId::new(&std_path(name))
}

/// The file std module `name` is read from, from std's parent: `std.graph` is `std/graph.cp`,
/// the name `read_dir_modules` gives it.
/// The extension of a module's file.
pub const SOURCE_EXT: &str = "cp";

pub fn std_path(name: &str) -> String {
    format!("{}.{SOURCE_EXT}", name.replace('.', "/"))
}

/// The modules of a std directory, by module name.
pub fn read_dir_modules(root: &Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    let mut dirs = vec![(root.to_path_buf(), STD.to_string())];
    while let Some((dir, module)) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let stem = path
                .file_stem()
                .map_or(String::new(), |s| s.to_string_lossy().into_owned());
            if path.is_dir() {
                dirs.push((path, format!("{module}.{stem}")));
            } else if path.extension().is_some_and(|e| e == SOURCE_EXT) {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    files.push((format!("{module}.{stem}"), text));
                }
            }
        }
    }
    files
}

impl Roots {
    /// No library but std. Std is no directory: its modules are the texts the database was
    /// given (`set_std`), and a module it lacks is no file to look for.
    pub fn std() -> Roots {
        Roots(Vec::new())
    }
    /// `std` and the libraries a `cp.toml` at or above `dir` names; a nearer one wins a name.
    pub fn from(dir: &Path) -> Roots {
        Roots::std().with_libs(dir)
    }
    /// These roots, then the libraries a `cp.toml` at or above `dir` names; a root named
    /// already, or by a nearer `cp.toml`, keeps its place.
    pub fn with_libs(self, dir: &Path) -> Roots {
        let Roots(mut roots) = self;
        let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
        let read = &mut |f: &Path| std::fs::read_to_string(f).ok();
        cpl_config::find_map(&dir, read, |at, config| {
            for line in cpl_config::table(config, "libs") {
                let Some((name, value)) = line.pair else {
                    continue;
                };
                let path = value.strip_prefix('"').and_then(|v| v.split('"').next());
                if let Some(path) = path {
                    if !roots.iter().any(|(n, _)| n == name) {
                        roots.push((name.to_string(), at.join(path)));
                    }
                }
            }
            None::<()>
        });
        Roots(roots)
    }
    /// The `Libraries` input of a program these roots are for.
    pub fn libraries(&self) -> Arc<[(Arc<str>, PathBuf)]> {
        self.0
            .iter()
            .map(|(n, p)| (n.as_str().into(), p.clone()))
            .collect()
    }
}

/// Each `use` line's module, the line, and where it is written.
/// The role a module fills, as `@role(prelude)` or `@role(core)`: a decorator above its first
/// `use` (R11.6).
pub fn module_role(items: &[Item]) -> Option<Role> {
    let Some(ast::Decl::Use(u)) = items.first().and_then(|it| it.item.decl()) else {
        return None;
    };
    let role = u.decorators().find_map(|x| {
        let attr = x
            .name()
            .and_then(|n| crate::attrs::Decorator::live(n.text()));
        attr.and_then(|attr| {
            crate::decls::form_role(&crate::decls::forms::AttrForm {
                attr,
                node: Some(x),
            })
        })
    });
    role
}

pub fn uses(items: &[Item]) -> impl Iterator<Item = (String, ast::UseDecl, SourceId)> + '_ {
    items.iter().filter_map(|it| match it.item.decl()? {
        ast::Decl::Use(u) => {
            let path = u.path().map(|t| t.text().to_string());
            let at = SourceId {
                item: it.id.clone(),
                span: u.syntax().span(),
            };
            Some((path.collect::<Vec<_>>().join("."), u, at))
        }
        _ => None,
    })
}

/// A module on a cycle of `use` edges, if there is one, and where it names the next.
pub fn cycle(edges: &[(String, String, Option<SourceId>)]) -> Option<(String, Option<&SourceId>)> {
    let mut out: HashMap<&str, Vec<(&str, Option<&SourceId>)>> = HashMap::new();
    for (a, b, at) in edges {
        out.entry(a).or_default().push((b, at.as_ref()));
    }
    // 0 unvisited, 1 on the path, 2 done.
    type Out<'a> = HashMap<&'a str, Vec<(&'a str, Option<&'a SourceId>)>>;
    fn visit<'a>(
        m: &'a str,
        out: &Out<'a>,
        state: &mut HashMap<&'a str, u8>,
        path: &mut Vec<(&'a str, Option<&'a SourceId>)>,
    ) -> Option<(String, Option<&'a SourceId>)> {
        match state.get(m) {
            Some(1) => {
                let i = path.iter().position(|(p, _)| *p == m)?;
                return Some((m.to_string(), path[i].1));
            }
            Some(2) => return None,
            _ => {}
        }
        state.insert(m, 1);
        for &(n, at) in out.get(m).into_iter().flatten() {
            path.push((m, at));
            if let Some(c) = visit(n, out, state, path) {
                return Some(c);
            }
            path.pop();
        }
        state.insert(m, 2);
        None
    }
    let mut state: HashMap<&str, u8> = HashMap::new();
    let mut starts: Vec<&str> = out.keys().copied().collect();
    starts.sort_unstable();
    starts
        .into_iter()
        .find_map(|m| visit(m, &out, &mut state, &mut Vec::new()))
}

impl crate::views::Lines for Loaded {
    fn program_line(&self, at: &SourceId) -> u32 {
        Loaded::program_line(self, at)
    }
}
