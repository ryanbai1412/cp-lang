//! The one table that turns a name's text into an id. Every table after it is keyed by `Sym`,
//! so a lookup that starts from text asks here first.
use std::collections::HashMap;
use std::sync::Arc;

pub use cpl_base::sym::{hash, Sym, SymMap};

/// Every name the declarations intern, by id.
#[derive(Default, Clone, PartialEq, Debug)]
pub struct Syms {
    texts: Arc<HashMap<Sym, Arc<str>>>,
}

cpl_persist::__if_encode! {
    impl cpl_persist::Encode for Syms {
        fn encode(&self, cx: &mut cpl_persist::EncodeCx) {
            let texts: Vec<String> = self.texts().into_iter().map(String::from).collect();
            cpl_persist::Encode::encode(&texts, cx);
        }
    }
}

/// Each name is interned under its text's hash, so the texts alone rebuild the table.
impl cpl_persist::Decode for Syms {
    fn decode(cx: &mut cpl_persist::DecodeCx<'_>) -> Result<Self, cpl_persist::Bad> {
        let mut out = Syms::default();
        for t in <Vec<String> as cpl_persist::Decode>::decode(cx)? {
            out.intern(&t);
        }
        Ok(out)
    }
}

impl Syms {
    pub fn intern(&mut self, text: &str) -> Sym {
        self.intern_as(text, Sym::of(text))
    }
    /// Interns `text` as `s`. Two texts with one id are an internal error, never a program's.
    fn intern_as(&mut self, text: &str, s: Sym) -> Sym {
        match self.texts.get(&s) {
            Some(t) => {
                collided(t, text, s);
            }
            None => {
                Arc::make_mut(&mut self.texts).insert(s, text.into());
            }
        }
        s
    }
    /// Every name of `other` interned here too.
    pub fn join(&mut self, other: &Syms) {
        for (s, t) in other.texts.iter() {
            self.intern_as(t, *s);
        }
    }
    /// The names interned, sorted by text.
    pub fn texts(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self.texts.values().map(|t| &**t).collect();
        out.sort_unstable();
        out
    }
    /// How many names are interned.
    pub fn len(&self) -> usize {
        self.texts.len()
    }
    pub fn is_empty(&self) -> bool {
        self.texts.is_empty()
    }
    /// The id of a name some declaration gave, or `None` when none did.
    pub fn get(&self, text: &str) -> Option<Sym> {
        let s = Sym::of(text);
        (self.texts.get(&s)).map(|t| collided(t, text, s))
    }
    /// The text of `s`, when it is one of these names.
    pub fn find(&self, s: Sym) -> Option<&str> {
        self.texts.get(&s).map(|t| &**t)
    }
    pub fn text(&self, s: Sym) -> &str {
        &self.texts[&s]
    }
}

/// `s`, the id `had` was interned as, checked to be `text`'s: two texts hashed to one id stop
/// the compiler as an internal error (decision 730).
pub fn collided(had: &str, text: &str, s: Sym) -> Sym {
    assert!(
        had == text,
        "internal error: names `{had}` and `{text}` hash to one id {s:?} (decision 730)"
    );
    s
}

/// Where a type's names find their ids: the declarations', and in a body also its own names,
/// such as a domain it declares.
pub trait SymLookup {
    fn get(&self, text: &str) -> Option<Sym>;
    fn text(&self, s: Sym) -> &str;
    /// The text of `s`, when it is one of these names.
    fn find(&self, s: Sym) -> Option<&str>;
}

impl SymLookup for Syms {
    fn get(&self, text: &str) -> Option<Sym> {
        Syms::get(self, text)
    }
    fn text(&self, s: Sym) -> &str {
        Syms::text(self, s)
    }
    fn find(&self, s: Sym) -> Option<&str> {
        Syms::find(self, s)
    }
}

/// The names one builder adds over a table it only reads, each interned here and joined into
/// the table after: an item's signature is built without writing the scope's names
/// (items.md 7(n)).
pub struct Added<'a> {
    base: &'a dyn SymLookup,
    added: Syms,
}

impl<'a> Added<'a> {
    pub fn over(base: &'a dyn SymLookup) -> Self {
        Added {
            base,
            added: Syms::default(),
        }
    }
    pub fn intern(&mut self, text: &str) -> Sym {
        match self.base.get(text) {
            Some(s) => s,
            None => self.added.intern(text),
        }
    }
    /// The names it added, none of them its base's.
    pub fn into_added(self) -> Syms {
        self.added
    }
}

impl SymLookup for Added<'_> {
    fn get(&self, text: &str) -> Option<Sym> {
        self.added.get(text).or_else(|| self.base.get(text))
    }
    fn text(&self, s: Sym) -> &str {
        match self.added.find(s) {
            Some(t) => t,
            None => self.base.text(s),
        }
    }
    fn find(&self, s: Sym) -> Option<&str> {
        self.added.find(s).or_else(|| self.base.find(s))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_is_siphash_2_4_under_the_reference_key() {
        // The reference implementation's vectors: key 00..0f, messages 00, 00 01, ...
        assert_eq!(hash(b""), 0x726fdb47dd0e0e31);
        assert_eq!(hash(&[0]), 0x74f839c593dc67fd);
        assert_eq!(hash(&(0..8).collect::<Vec<u8>>()), 0x93f5f5799a932462);
        assert_eq!(hash(&(0..15).collect::<Vec<u8>>()), 0xa129ca6149be45e5);
    }

    #[test]
    fn a_name_has_its_id_whatever_was_interned_before() {
        let (mut a, mut b) = (Syms::default(), Syms::default());
        let xs = a.intern("x");
        a.intern("y");
        b.intern("y");
        assert_eq!(b.intern("x"), xs);
        assert!(a == b);
    }

    #[test]
    #[should_panic(expected = "internal error: names `a` and `b` hash to one id")]
    fn two_names_with_one_id_are_an_internal_error() {
        let mut syms = Syms::default();
        syms.intern_as("a", Sym(7));
        syms.intern_as("b", Sym(7));
    }
}
