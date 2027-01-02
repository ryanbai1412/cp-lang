//! How a query key or answer reads to an agent (plan/next/design/signals.md 1a): the item it is
//! about by path, and its other parts as typed fields, never `Debug` text. A part names itself
//! (`file`, `copy`, `ty`), and an item number is named through [`Names`], which reads only what
//! the database already holds, so showing a key never computes or records anything.
use crate::build::Build;
use crate::ids::{DeclKey, FileId, ItemId, ItemKey, ItemNo, ItemPath, SourceId};
use crate::log::Val;
use std::sync::Arc;

/// Item paths by number, from answers already computed; `None` for one not yet known.
pub trait Names {
    fn item(&self, no: ItemNo) -> Option<String>;
}

/// No names: every item number shows as `#` and its hex.
pub struct NoNames;
impl Names for NoNames {
    fn item(&self, _: ItemNo) -> Option<String> {
        None
    }
}

/// A shown key: the first item named is its item; every other part is a field.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub item: Option<String>,
    pub fields: Vec<(&'static str, Val<'static>)>,
}

impl Shown {
    pub fn of<T: Show + ?Sized>(t: &T, names: &dyn Names) -> Shown {
        let mut out = Shown::default();
        t.show(names, &mut out);
        out
    }
    pub fn item(&mut self, path: String) {
        match self.item {
            None => self.item = Some(path),
            Some(_) => self.field("item", Val::Text(path)),
        }
    }
    pub fn field(&mut self, k: &'static str, v: Val<'static>) {
        self.fields.push((k, v));
    }
    /// `k` as how many there are: a large answer shows its parts' counts, and `dump` the rest.
    pub fn count(&mut self, k: &'static str, n: usize) {
        self.field(k, Val::from(n));
    }
    /// `k` as the list of `each`'s texts.
    pub fn seq<T: Show>(
        &mut self,
        k: &'static str,
        each: impl IntoIterator<Item = T>,
        names: &dyn Names,
    ) {
        let texts: Vec<String> = each
            .into_iter()
            .map(|t| Shown::of(&t, names).text())
            .collect();
        self.field(k, Val::Text(format!("[{}]", texts.join(", "))));
    }
    /// One line: `item k=v ...`, for an error message.
    pub fn text(&self) -> String {
        let mut s = self.item.clone().unwrap_or_default();
        for (k, v) in &self.fields {
            s += &format!("{}{k}={v}", if s.is_empty() { "" } else { " " });
        }
        s
    }
}

/// A key part an agent can read; see the module doc.
pub trait Show {
    fn show(&self, names: &dyn Names, out: &mut Shown);
}

/// Item number `no` by path, or `#` and its hex while no answer names it.
pub fn item_path(no: ItemNo, names: &dyn Names) -> String {
    names.item(no).unwrap_or_else(|| format!("#{:016x}", no.0))
}

/// `module.name`, or the module alone for a file's top level.
pub fn path_of(item: &ItemId) -> String {
    match &*item.name {
        "" => item.module.to_string(),
        name => format!("{}.{name}", item.module),
    }
}

impl Show for () {
    fn show(&self, _: &dyn Names, _: &mut Shown) {}
}
impl Show for bool {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.field("flag", Val::Bool(*self));
    }
}
macro_rules! ints {
    ($($t:ty),*) => {$(
        impl Show for $t {
            fn show(&self, _: &dyn Names, out: &mut Shown) {
                out.field("n", Val::from(*self));
            }
        }
    )*};
}
ints!(u32, u64, usize, i64);
impl Show for str {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.field("name", Val::Text(self.into()));
    }
}
impl Show for String {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.as_str().show(names, out);
    }
}
impl<T: Show + ?Sized> Show for Arc<T> {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        (**self).show(names, out);
    }
}
impl Show for std::path::PathBuf {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.field("path", Val::Text(self.display().to_string()));
    }
}
impl Show for FileId {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.field("file", Val::Text(self.path().into()));
    }
}
impl Show for crate::ids::LibId {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        match self {
            Self::Std => out.field("library", Val::Str("std")),
            Self::Named { root, name } => {
                root.show(names, out);
                out.field("library", Val::Text(name.to_string()));
            }
            Self::Program(root) => {
                root.show(names, out);
                out.field("library", Val::Str("program"));
            }
        }
    }
}

impl Show for crate::ids::ModRef {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.lib.show(names, out);
        out.field("module", Val::Text(self.path.to_string()));
        if self.nth != 0 {
            out.field("nth", Val::from(self.nth));
        }
    }
}

impl Show for ItemNo {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        out.item(item_path(*self, names));
    }
}
impl Show for ItemId {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.item(path_of(self));
        if self.nth != 0 && self.nth != u32::MAX {
            out.field("nth", Val::from(self.nth));
        }
    }
}
impl Show for ItemKey {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.item.show(names, out);
        if self.at != 0 {
            out.field("at", Val::from(self.at));
        }
    }
}
impl Show for ItemPath {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.item(format!("{}.{}", self.module, self.name));
        if let Some(n) = self.arity {
            out.field("arity", Val::from(n));
        }
        if self.nth != 0 {
            out.field("nth", Val::from(self.nth));
        }
    }
}
/// What it declares, its item, its name and a local's binder.
impl Show for DeclKey {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        use DeclKey as K;
        let (kind, path, name, binder) = match self {
            K::Module(m) => {
                out.item(m.to_string());
                return out.field("decl", Val::Text("module".to_string()));
            }
            K::Root(r) => {
                out.item(r.to_string());
                return out.field("decl", Val::Text("root".to_string()));
            }
            K::Decorator(x) => {
                out.item(format!("@{x}"));
                return out.field("decl", Val::Text("decorator".to_string()));
            }
            K::Owned { owner, path } => {
                owner.show(names, out);
                return out.field("owns", Val::Text(path.clone()));
            }
            K::Item(p) => ("item", p, None, None),
            K::TopValue { item, name } => ("top_value", item, Some(name), None),
            K::Local { item, name, binder } => ("local", item, Some(name), Some(*binder)),
            K::Param { fn_, name } => ("param", fn_, Some(name), None),
            K::Field { owner, name } => ("field", owner, Some(name), None),
            K::Variant { owner, name } => ("variant", owner, Some(name), None),
            K::Generic { item, name } => ("generic", item, Some(name), None),
            K::CtxField { ctx, name } => ("ctx_field", ctx, Some(name), None),
            K::Label { item, name, binder } => ("label", item, Some(name), Some(*binder)),
            K::Domain { item, name, binder } => ("domain", item, Some(name), Some(*binder)),
        };
        path.show(names, out);
        out.field("decl", Val::Text(kind.to_string()));
        if let Some(n) = name {
            out.field("name", Val::Text(n.clone()));
        }
        if let Some(b) = binder {
            out.field("binder", Val::from(b));
        }
    }
}
impl Show for SourceId {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.item.show(names, out);
        self.span.show(names, out);
    }
}
impl Show for cpl_diag::Span {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.field("span", Val::Text(format!("{}..{}", self.start, self.end)));
    }
}
/// The build is the run's config, which the identity line already names (signals.md 3.1).
impl Show for Build {
    fn show(&self, _: &dyn Names, _: &mut Shown) {}
}
/// The checks kept, as the bits of their names in `CheckName` order.
impl Show for crate::build::Checks {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        let kept: Vec<&str> = (crate::build::CheckName::ALL.iter())
            .filter(|(_, c)| self.keeps(*c))
            .map(|(n, _)| *n)
            .collect();
        out.field("checks", Val::Text(kept.join(" ")));
    }
}
impl<T: Show> Show for Option<T> {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        if let Some(t) = self {
            t.show(names, out);
        }
    }
}
/// A list as one field, named by its parts' own field, holding each part's text.
impl<T: Show> Show for [T] {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        list(self.iter(), names, out);
    }
}
impl<T: Show> Show for Vec<T> {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.as_slice().show(names, out);
    }
}
impl<T: Show> Show for std::collections::BTreeSet<T> {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        list(self.iter(), names, out);
    }
}
/// A map as a list of its entries, each its key's parts then its value's.
impl<K: Show, V: Show> Show for std::collections::BTreeMap<K, V> {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        list(self.iter(), names, out);
    }
}
impl<T: Show + ?Sized> Show for &T {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        (**self).show(names, out);
    }
}

fn list<'a, T: Show + 'a>(each: impl Iterator<Item = T>, names: &dyn Names, out: &mut Shown) {
    let parts: Vec<Shown> = each.map(|t| Shown::of(&t, names)).collect();
    let key = (parts.iter())
        .find_map(|p| (p.item.as_ref().map(|_| "items")).or(p.fields.first().map(|f| f.0)))
        .unwrap_or("items");
    let texts: Vec<String> = parts.iter().map(Shown::text).collect();
    out.field(key, Val::Text(format!("[{}]", texts.join(", "))));
}
macro_rules! tuples {
    ($(($($n:tt $t:ident),+)),*) => {$(
        impl<$($t: Show),+> Show for ($($t,)+) {
            fn show(&self, names: &dyn Names, out: &mut Shown) {
                $(self.$n.show(names, out);)+
            }
        }
    )*};
}
tuples!((0 A, 1 B), (0 A, 1 B, 2 C), (0 A, 1 B, 2 C, 3 D), (0 A, 1 B, 2 C, 3 D, 4 E));

/// An answer that may be an error: `ok=false` and the error's parts.
impl<T: Show, E: Show> Show for Result<T, E> {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        match self {
            Ok(t) => t.show(names, out),
            Err(e) => {
                out.field("ok", Val::Bool(false));
                e.show(names, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct One;
    impl Names for One {
        fn item(&self, no: ItemNo) -> Option<String> {
            (no.0 == 1).then(|| "std.list.List.push".into())
        }
    }

    #[test]
    fn a_key_shows_its_item_and_named_fields() {
        let s = Shown::of(&(ItemNo(1), true, 3u64), &One);
        assert_eq!(s.item.as_deref(), Some("std.list.List.push"));
        assert_eq!(s.text(), "std.list.List.push flag=true n=3");
    }

    #[test]
    fn an_unnamed_item_shows_its_number() {
        assert_eq!(Shown::of(&ItemNo(2), &One).text(), "#0000000000000002");
    }

    #[test]
    fn a_list_is_one_field() {
        let s = Shown::of(&vec![ItemNo(1), ItemNo(2)], &One);
        assert_eq!(s.text(), "items=[std.list.List.push, #0000000000000002]");
    }
}
