//! `scope(module)` (items.md 2a): what each name means in a module, made from the names its own
//! items declare and what the modules it can see export, never from another item's signature.
//! Ids come from each declaration's key, so a module's names need no other module's rows.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::attrs::Decorator;
use crate::decls::forms::{Form, StructForm, UseForm};
use crate::decls::read::ModuleRead;
use crate::decls::{AliasId, ConstId, ContextId, ModId, Named, View};
use crate::sym::{Sym, SymMap, Syms};
use crate::ty::{FnId, StructId, TraitId};
use cpl_base::ids::{ItemId, ItemKey, ItemNo, Numbered};

impl crate::decls::forms::FnForm {
    /// A program's getter contributes a dot name only (R06.4.2).
    pub(crate) fn receiver_getter(&self) -> bool {
        self.params.first().is_some_and(|p| p.is_self)
            && self.attrs.iter().any(|a| a.attr == Decorator::Get)
    }
}

/// What a module declares by name, read from its own items alone.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct OwnNames {
    pub own: BTreeMap<String, Named>,
    /// Refusals are numbered locally, including those shadowed by a later name.
    refused: usize,
    /// Local extensions are available on a receiver, but leave plain calls in scope.
    pub getters: Vec<(Sym, FnId)>,
    pub public: BTreeSet<String>,
    pub uses: Vec<UseForm>,
    /// Each `@free_form` method of its traits: the trait, the method's name and its fn.
    pub free_forms: Vec<(TraitId, Sym, FnId)>,
    /// Each struct a `@word(w)` names `w` too (R06.4.15).
    pub words: Vec<(String, StructId)>,
    /// Each `@memo_table(w)` struct, by its word and its name (R06.4.1).
    pub memo_tables: Vec<(String, String)>,
}

/// The module whose top-level statements run: what decides which of its items name nothing.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Library,
    Program,
}

/// The id of the `at`-th declaration of its kind that `item` makes.
fn id<I: Numbered>(salt: u64, item: &ItemId, at: u32) -> I {
    I::of(ItemNo::of_key(
        salt,
        &ItemKey {
            item: item.clone(),
            at,
        },
    ))
}

/// Per item and kind, how many declarations it has made: the next one's `at`.
#[derive(Default)]
pub(crate) struct Ats(BTreeMap<(ItemId, u8), u32>);

impl Ats {
    pub(crate) fn next_struct(&mut self, salt: u64, item: &ItemId) -> StructId {
        self.next(salt, item, STRUCT)
    }

    fn next<I: Numbered>(&mut self, salt: u64, item: &ItemId, kind: u8) -> I {
        let at = self.0.entry((item.clone(), kind)).or_default();
        *at += 1;
        id(salt, item, *at - 1)
    }
}

const STRUCT: u8 = 0;
const TRAIT: u8 = 1;
const FN: u8 = 2;
const ALIAS: u8 = 3;
const CONST: u8 = 4;
const CONTEXT: u8 = 5;

/// The names a module declares, read from `read`, its items read as forms. `made` are the
/// forms the library makes in it (the core's records), their names in `made_syms`;
/// `memo_words` are the words of the `@memo_table` structs the program sees, whose
/// `@memo(word)` fns name nothing.
pub fn own_names<E>(
    read: &ModuleRead,
    (made, made_syms): (&[(ItemId, Form)], &Syms),
    kind: Kind,
    salt: u64,
    memo_words: &BTreeSet<String>,
    mut joined: impl FnMut(FnId, FnId) -> Result<bool, E>,
) -> Result<OwnNames, E> {
    let mut syms = Syms::default();
    let (forms, _) = read.joined(&mut syms);
    for n in made.iter().filter_map(|(_, f)| f.name()) {
        syms.intern(made_syms.text(n));
    }
    let mut out = OwnNames::default();
    out.public.extend(read.public().iter().cloned());
    let memo = match kind {
        Kind::Program => {
            let local = crate::synth::memo_tables(&[&forms], &mut syms);
            crate::synth::memo_items(&forms, &mut syms, |w, names| {
                memo_words.contains(names.text(w)) || local.iter().any(|(key, ..)| *key == w)
            })
        }
        Kind::Library => BTreeSet::new(),
    };
    let mut ats = Ats::default();
    let mut enums = Vec::new();
    for (item, f) in &forms {
        if let Form::Enum(e) = f {
            enums.extend(
                crate::synth::enum_structs(e, &mut syms)
                    .into_iter()
                    .map(|s| (item.clone(), Form::Struct(s))),
            );
        }
    }
    for (_, f) in made.iter().chain(&enums) {
        if let (true, Some(n)) = (f.public(), f.name()) {
            out.public.insert(syms.text(n).to_string());
        }
    }
    let written = forms.iter().filter(|(_, f)| !matches!(f, Form::Enum(_)));
    let mut functions = Vec::new();
    for (item, f) in written.chain(made).chain(&enums) {
        if let Form::Fn(f) = f {
            if !memo.contains(item) {
                functions.push((item, f));
            }
            continue;
        }
        let cx = Namer {
            salt,
            kind,
            syms: &syms,
        };
        cx.name(&mut out, &mut ats, item, f);
    }
    // Collection installs function heads after every type has a name.
    for (item, f) in functions {
        let id = ats.next(salt, item, FN);
        if kind == Kind::Program && f.receiver_getter() {
            out.getters.push((f.name, id));
        } else {
            bind_fn(&mut out.own, syms.text(f.name).to_owned(), id, &mut joined)?;
        }
    }
    export_free_forms(&mut out, &syms);
    Ok(out)
}

/// Keep the first function of a valid overload set. On a clash the
/// later declaration becomes the head for subsequent recovery.
pub(crate) fn bind_fn<E>(
    own: &mut BTreeMap<String, Named>,
    name: String,
    id: FnId,
    joined: impl FnOnce(FnId, FnId) -> Result<bool, E>,
) -> Result<bool, E> {
    if let Some(&Named::Fn(first)) = own.get(&name) {
        if joined(first, id)? {
            return Ok(false);
        }
    }
    own.insert(name, Named::Fn(id));
    Ok(true)
}

/// What naming one form reads besides the form.
struct Namer<'a> {
    salt: u64,
    kind: Kind,
    syms: &'a Syms,
}

impl Namer<'_> {
    fn text(&self, s: Sym) -> String {
        self.syms.text(s).to_string()
    }

    /// Names `f`, written in `item`, among `out`.
    fn name(&self, out: &mut OwnNames, ats: &mut Ats, item: &ItemId, f: &Form) {
        let salt = self.salt;
        match f {
            Form::Struct(sd) => self.name_struct(out, ats, item, sd),
            Form::Trait(t) => {
                let tr: TraitId = ats.next(salt, item, TRAIT);
                out.own.insert(self.text(t.name), Named::Trait(tr));
                for m in t.methods.iter().chain(&t.laws) {
                    let f: FnId = ats.next(salt, item, FN);
                    let free = m.attrs.iter().any(|x| x.attr == Decorator::FreeForm);
                    if free && m.params.first().is_some_and(|p| p.is_self) {
                        out.free_forms.push((tr, m.name, f));
                    }
                }
            }
            // `type Z = Mod(p)` runs where the program writes it (R11.1.1).
            Form::Alias(a)
                if self.kind == Kind::Program && crate::decls::tyconv::takes_values(&a.ty) => {}
            Form::Alias(a) => {
                let x: AliasId = ats.next(salt, item, ALIAS);
                out.own.insert(self.text(a.name), Named::Alias(x));
            }
            Form::Const {
                name,
                value: Some(_),
                ..
            } => {
                let x: ConstId = ats.next(salt, item, CONST);
                out.own.insert(self.text(*name), Named::Const(x));
            }
            Form::Context { name, .. } => {
                let x: ContextId = ats.next(salt, item, CONTEXT);
                out.own.insert(self.text(*name), Named::Context(x));
            }
            Form::Use(u) => out.uses.push(u.clone()),
            Form::Impl(_) => {}
            // E0611 says it (`top_vars`).
            Form::Stmt(cpl_syntax::ast::Stmt::Let(l))
                if self.kind == Kind::Library && l.is_var() => {}
            // A library item the slice does not build is a name only a use of says is refused.
            other => {
                if let (Kind::Library, Some(n)) = (self.kind, other.name()) {
                    out.own.insert(self.text(n), Named::Refused(out.refused));
                    out.refused += 1;
                }
            }
        }
    }

    /// Struct `sd`: the first of a name and an arity is the name's; a `@word` and a
    /// `@memo_table` struct are found by their word too.
    fn name_struct(&self, out: &mut OwnNames, ats: &mut Ats, item: &ItemId, sd: &StructForm) {
        let s = ats.next_struct(self.salt, item);
        for _ in &sd.consts {
            ats.next::<ConstId>(self.salt, item, CONST);
        }
        let name = self.text(sd.name);
        if !matches!(out.own.get(&name), Some(Named::Struct(_))) {
            out.own.insert(name.clone(), Named::Struct(s));
        }
        let word = sd.attrs.iter().find(|x| x.attr == Decorator::Word);
        if let Some(w) = word.and_then(|x| x.name_arg()) {
            out.words.push((w, s));
        }
        let memo = sd.attrs.iter().find(|x| x.attr == Decorator::MemoTable);
        if let Some(w) = memo.and_then(|x| x.name_arg()) {
            out.memo_tables.push((w, name));
        }
    }
}

/// A module's `pub` traits' `@free_form` methods are its own `pub` names, so a `use` of the
/// module slices one as it slices its fns (R01.10.1). A name two of its traits give is
/// neither's; a name the module declares itself stays its own.
fn export_free_forms(out: &mut OwnNames, syms: &Syms) {
    let public_traits: BTreeSet<TraitId> = (out.own.iter())
        .filter(|(n, _)| out.public.contains(*n))
        .filter_map(|(_, x)| {
            if let Named::Trait(t) = x {
                Some(*t)
            } else {
                None
            }
        })
        .collect();
    let mut by: BTreeMap<String, Vec<FnId>> = BTreeMap::new();
    for (t, name, f) in &out.free_forms {
        if public_traits.contains(t) {
            by.entry(syms.text(*name).to_string()).or_default().push(*f);
        }
    }
    for (name, fs) in by {
        export_free_name(&mut out.own, &mut out.public, name, &fs, |id| {
            out.free_forms.iter().any(|(_, _, f)| f == id)
        });
    }
}

/// Collection can visit a name again after more traits have been
/// built. Only withdraw a previous export if it too was a free form.
pub(crate) fn export_free_name(
    own: &mut BTreeMap<String, Named>,
    public: &mut BTreeSet<String>,
    name: String,
    functions: &[FnId],
    is_free: impl FnOnce(&FnId) -> bool,
) {
    let existing = own.get(&name);
    if let ([f], None) = (functions, existing) {
        own.insert(name.clone(), Named::Fn(*f));
        public.insert(name);
    } else if functions.len() > 1 && matches!(existing, Some(Named::Fn(g)) if is_free(g)) {
        own.remove(&name);
        public.remove(&name);
    }
}

/// What every module of a program or library declares, from which a module's scope is made.
pub struct Modules<'a> {
    pub names: &'a [String],
    pub own: &'a [Arc<OwnNames>],
    pub within: &'a [Option<ModId>],
    pub prelude: &'a BTreeMap<String, String>,
    pub core: Option<ModId>,
}

/// Borrowed inputs for name lookup. During collection a module may
/// still be gaining overloads. A keyed scope has the final names.
pub(crate) struct Bindings<'a> {
    pub own: Cow<'a, BTreeMap<String, Named>>,
    pub public: &'a BTreeSet<String>,
    pub uses: &'a [UseForm],
}

impl OwnNames {
    /// The diagnostics table concatenates refusals in load order. Translate
    /// indices here so inserting a module leaves every other own answer valid.
    fn bindings(&self, offset: &mut usize) -> Bindings<'_> {
        let mut own = Cow::Borrowed(&self.own);
        if self.refused > 0 && *offset > 0 {
            for binding in own.to_mut().values_mut() {
                if let Named::Refused(i) = binding {
                    *i += *offset;
                }
            }
        }
        *offset += self.refused;
        Bindings {
            own,
            public: &self.public,
            uses: &self.uses,
        }
    }
}

pub(crate) struct Scopes<'a> {
    pub names: &'a [String],
    pub modules: Vec<Bindings<'a>>,
    pub within: &'a [Option<ModId>],
    pub prelude: Vec<(&'a String, &'a String)>,
    pub core: Option<ModId>,
}

/// What each name means in a module and what it exports. The module answer owns diagnostics.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Scope {
    pub view: Arc<View>,
    /// The names two of its `use` lines import as different items, by number.
    pub ambiguous: Vec<Sym>,
    pub exports: Arc<SymMap<(Named, bool)>>,
}

/// `scope(m)`: `program` says whether `m` is the program's, which alone sees the prelude.
pub fn scope(ms: &Modules, mi: usize, program: bool) -> Scope {
    let mut offset = 0;
    let inputs = Scopes {
        names: ms.names,
        modules: ms.own.iter().map(|o| o.bindings(&mut offset)).collect(),
        within: ms.within,
        prelude: ms.prelude.iter().collect(),
        core: ms.core,
    };
    let (v, mut ambiguous) = view(&inputs, mi, program);
    let mut view: View = v.iter().map(|(n, x)| (Sym::of(n), *x)).collect();
    let free = ms.own.iter().flat_map(|o| o.free_forms.iter().copied());
    free_names(&inputs.modules[mi], free, &mut view, &mut ambiguous);
    for (w, s) in ms.own.iter().flat_map(|o| &o.words) {
        if view.values().any(|x| *x == Named::Struct(*s)) {
            view.entry(Sym::of(w)).or_insert(Named::Struct(*s));
        }
    }
    let mut homes: Vec<(&str, usize, &str)> = (ms.own.iter().enumerate())
        .flat_map(|(home, o)| {
            o.memo_tables
                .iter()
                .map(move |(w, n)| (w.as_str(), home, n.as_str()))
        })
        .collect();
    homes.sort();
    for (w, home, name) in homes {
        if let Some(t) = ms.own[home].own.get(name) {
            view.insert(Sym::of(&crate::synth::memo_key(w)), *t);
        }
    }
    let mut exports: SymMap<_> = (export_map(&inputs, mi).into_iter())
        .map(|(n, x)| (Sym::of(&n), x))
        .collect();
    for &(name, f) in &ms.own[mi].getters {
        exports.insert(name, (Named::Fn(f), false));
    }
    let ambiguous: Vec<Sym> = ambiguous.into_iter().map(Sym).collect();
    Scope {
        view: Arc::new(view),
        ambiguous,
        exports: Arc::new(exports),
    }
}

/// Prelude, core, imports and inline modules, then local definitions (R11.2.3).
pub(crate) fn view(
    ms: &Scopes,
    mi: usize,
    program: bool,
) -> (BTreeMap<String, Named>, BTreeSet<u64>) {
    let mut ambiguous = BTreeSet::new();
    let mut v = outer_view(ms, mi, program, &mut ambiguous);
    v.extend(ms.modules[mi].own.iter().map(|(n, x)| (n.clone(), *x)));
    (v, ambiguous)
}

/// What each name means in module `mi` apart from what it declares itself.
pub(crate) fn outer_view(
    ms: &Scopes,
    mi: usize,
    program: bool,
    ambiguous: &mut BTreeSet<u64>,
) -> BTreeMap<String, Named> {
    let index = |m: &str| ms.names.iter().position(|n| n == m);
    let export = |t: usize, n: &str| exported(ms, t, n);
    let mut v = BTreeMap::new();
    if program {
        for &(n, m) in &ms.prelude {
            if let Some(x) = index(m).and_then(|t| export(t, n)) {
                v.insert(n.clone(), x);
            }
        }
    }
    // Every other module uses what the core exports, as if by `use core.*`.
    if let Some(core) = ms.core.map(|c| c.0).filter(|&c| c != mi) {
        for n in exports(ms, core) {
            if let Some(x) = export(core, &n) {
                v.insert(n, x);
            }
        }
    }
    imports_into(ms, mi, &mut v, ambiguous);
    // An inline module is a name of the module it sits in, and `m.T` its `pub T` (R11.1.3).
    for (t, w) in ms.within.iter().enumerate() {
        if *w == Some(ModId(mi)) {
            let m = ms.names[t].rsplit('.').next().unwrap_or("");
            v.insert(m.to_string(), Named::Module(ModId(t)));
            for n in exports(ms, t) {
                if let Some(x) = export(t, &n) {
                    v.insert(format!("{m}.{n}"), x);
                }
            }
        }
    }
    v
}

/// What module `mi`'s `use` lines name, into its view `v`.
fn imports_into(
    ms: &Scopes,
    mi: usize,
    v: &mut BTreeMap<String, Named>,
    ambiguous: &mut BTreeSet<u64>,
) {
    let export = |t: usize, n: &str| exported(ms, t, n);
    let mut imported: BTreeMap<String, Named> = BTreeMap::new();
    for s in ms.modules[mi].uses {
        // An unknown module is the loader's to report.
        let Some((t, module, ns)) = s.imported_from(ms.names) else {
            continue;
        };
        if s.glob {
            for n in ms.modules[t].public {
                if let Some(x) = export(t, n) {
                    v.insert(n.clone(), x);
                }
            }
            continue;
        }
        // `use std.segtree` names the module: `segtree.SegTree` is its `pub SegTree` (R11.2.1).
        if ns.is_empty() {
            let m = (s.alias.as_deref()).unwrap_or(module.rsplit('.').next().unwrap_or(""));
            v.insert(m.to_string(), Named::Module(ModId(t)));
            for n in exports(ms, t) {
                if let Some(x) = export(t, &n) {
                    v.insert(format!("{m}.{n}"), x);
                }
            }
            continue;
        }
        for n in ns {
            match export(t, n) {
                Some(_) if ms.modules[mi].own.contains_key(n) => continue,
                // Two imports of one name stay ambiguous where it is used (R08.1.4).
                Some(x) if imported.get(n).is_some_and(|y| *y != x) => {
                    v.remove(n);
                    ambiguous.insert(Sym::of(n).0);
                }
                Some(x) => {
                    v.insert(n.clone(), x);
                    imported.insert(n.clone(), x);
                }
                None => continue,
            }
        }
    }
}

/// The names module `t` declares or exports, what each means, and whether another module may
/// name it.
pub(crate) fn export_map(ms: &Scopes, t: usize) -> BTreeMap<String, (Named, bool)> {
    let o = &ms.modules[t];
    let mut m: BTreeMap<String, (Named, bool)> = (o.own.iter())
        .map(|(n, x)| (n.clone(), (*x, o.public.contains(n))))
        .collect();
    for n in exports(ms, t) {
        if let Some(x) = exported(ms, t, &n) {
            m.insert(n, (x, true));
        }
    }
    m
}

/// The names module `t` exports: its `pub` declarations and what its `pub use` lines name.
fn exports(ms: &Scopes, t: usize) -> Vec<String> {
    let o = &ms.modules[t];
    let mut out: Vec<String> = o.public.iter().cloned().collect();
    for s in o.uses.iter().filter(|s| s.public) {
        out.extend(s.names.iter().cloned());
    }
    out
}

/// What `n` means to a module that imports it from module `t`: a `pub` declaration of `t`'s,
/// or what a `pub use` line of `t`'s names it, followed to the module that declares it.
pub(crate) fn exported(ms: &Scopes, t: usize, n: &str) -> Option<Named> {
    let mut seen = BTreeSet::new();
    let mut t = t;
    loop {
        let o = &ms.modules[t];
        if o.public.contains(n) {
            return o.own.get(n).copied();
        }
        if !seen.insert(t) {
            return None;
        }
        t = (o.uses.iter().filter(|s| s.public)).find_map(|s| {
            let named = s.glob || s.names.iter().any(|x| x == n);
            let module = s.path.join(".");
            named
                .then(|| ms.names.iter().position(|m| *m == module))
                .flatten()
        })?;
    }
}

/// A view gains each `@free_form` method of a trait it has, under the method's name, at the
/// trait's own level: a trait the module declares gives a name no import hides, an imported
/// one an imported name, and a prelude one a prelude name. At its level an ordinary name of
/// the spelling wins, except that two explicit imports of it, or two traits' methods, are
/// ambiguous (R01.10.1, R11.2.3).
pub(crate) fn free_names(
    own: &Bindings,
    free: impl Iterator<Item = (TraitId, Sym, FnId)>,
    v: &mut View,
    ambiguous: &mut BTreeSet<u64>,
) {
    const OWN: u8 = 3;
    const IMPORTED: u8 = 2;
    let own_syms: BTreeSet<u64> = own.own.keys().map(|n| Sym::of(n).0).collect();
    let imported: BTreeSet<u64> = (own.uses.iter())
        .filter(|s| !s.glob)
        .flat_map(|s| match s.names.is_empty() {
            false => s.names.iter().collect::<Vec<_>>(),
            true => s.path.last().into_iter().collect(),
        })
        .map(|n| Sym::of(n).0)
        .collect();
    let level = |n: Sym| match (own_syms.contains(&n.0), imported.contains(&n.0)) {
        (true, _) => OWN,
        (false, true) => IMPORTED,
        (false, false) => 1,
    };
    let mut traits: BTreeMap<TraitId, u8> = BTreeMap::new();
    for (n, x) in v.iter() {
        if let Named::Trait(t) = x {
            let l = traits.entry(*t).or_default();
            *l = (*l).max(level(*n));
        }
    }
    let mut found: BTreeMap<u64, (u8, Vec<FnId>)> = BTreeMap::new();
    for (t, name, f) in free {
        let Some(&l) = traits.get(&t) else { continue };
        let at = found.entry(name.0).or_default();
        if l > at.0 {
            *at = (l, Vec::new());
        }
        if l == at.0 {
            at.1.push(f);
        }
    }
    for (name, (l, fs)) in found {
        let name = Sym(name);
        let have = (v.contains_key(&name) || ambiguous.contains(&name.0)).then(|| level(name));
        match (have, &fs[..]) {
            // `use m.{f}` already named this method.
            (Some(_), [f]) if v.get(&name) == Some(&Named::Fn(*f)) => {}
            (Some(h), _) if h > l || (h == l && h != IMPORTED) => {}
            (_, [f]) if have.is_none_or(|h| h < l) => {
                ambiguous.remove(&name.0);
                v.insert(name, Named::Fn(*f));
            }
            (Some(_) | None, _) => {
                v.remove(&name);
                ambiguous.insert(name.0);
            }
        }
    }
}

cpl_persist::persist!(OwnNames {
    own,
    refused,
    getters,
    public,
    uses,
    free_forms,
    words,
    memo_tables,
});

impl cpl_base::show::Show for OwnNames {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("own", self.own.len());
        out.count("public", self.public.len());
        out.count("uses", self.uses.len());
    }
}

impl cpl_base::show::Show for Scope {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("view", self.view.len());
        out.count("exports", self.exports.len());
    }
}
