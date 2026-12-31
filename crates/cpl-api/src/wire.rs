//! The api's answers as JSON (core.md §9). Each type's encoder, decoder and schema come from one
//! `wire!` line naming its fields or variants, so the three cannot disagree, and a field or
//! variant the line leaves out is a compile error. `crates/cpl-api/schema.json` is [`schema`],
//! generated and checked in: check api.schema-current holds it to the types, and check
//! api.schema-compatible holds each change of it to [`breaks`].
//!
//! - A struct is an object with a member per field. A field that is `None` is left out, and a
//!   missing member or `null` reads back as `None`; members a reader does not know are ignored,
//!   so a newer writer's optional fields reach an older reader harmlessly.
//! - An enum of bare variants is the variant's name. Any other enum is an object whose `kind` is
//!   the variant's name, with its fields as members, or one `value` for a variant holding one.
//! - A pair is a two-element array, bytes an array of integers `0..=255`, a `FileId` its path.
//!
//! `Diagnostic` is not on the wire yet: its api shape waits on the `Diagnostic.file` decision
//! (core.md §8); `cpl check --json` keeps its own shape (`cpl_diag::json`).
use crate::{
    Card, CardField, CardFields, CardMembers, CardMethod, CardParam, Change, Completion,
    CompletionKind, Completions, DeclKey, DeclRef, Depth, Edit, Fact, Fold, FoldKind, Foreign,
    Highlight, Hover, ItemPath, LimitKind, Limits, OutlineItem, Related, RenameError, RunEnd,
    RunInput, RunResult, Signature, SignatureHelp, SymbolKind, TokenKind, TokenMods, Use, UseKind,
};
use cpl_diag::{FileId, Span};
use cpl_json::Value;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

/// The schema's version, `[major, minor]` on the wire: a change that only adds optional fields
/// raises the minor, any other the major (core.md §8).
pub const SCHEMA: (u32, u32) = (2, 0);

/// Named types by name: what `$ref`s in a schema point at.
pub type Defs = BTreeMap<String, Value>;

/// A value the wire can carry.
pub trait Wire: Sized {
    /// Whether `null` (and so a missing member) is a value of the type: only `Option`.
    const NULLABLE: bool = false;
    fn to_json(&self) -> Value;
    fn from_json(v: &Value) -> Result<Self, WireError>;
    /// The type's schema: a `$ref` for a named type, which it adds to `defs` with every named
    /// type it reaches.
    fn schema(defs: &mut Defs) -> Value;
}

/// Why a value is not one of the type it was read as, and where in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WireError {
    /// Member names and indices from the outermost value in.
    pub path: Vec<String>,
    pub message: String,
}

impl WireError {
    fn new(message: impl Into<String>) -> WireError {
        WireError {
            path: Vec::new(),
            message: message.into(),
        }
    }

    fn within(mut self, at: impl Into<String>) -> WireError {
        self.path.insert(0, at.into());
        self
    }
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.path.is_empty() {
            true => f.write_str(&self.message),
            false => write!(f, "at {}: {}", self.path.join("."), self.message),
        }
    }
}

impl std::error::Error for WireError {}

fn expected<T>(what: &str, v: &Value) -> Result<T, WireError> {
    let found = match v {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Int(_) => "an integer",
        Value::Float(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    };
    Err(WireError::new(format!("expected {what}, found {found}")))
}

fn schema_of<const N: usize>(members: [(&str, Value); N]) -> Value {
    cpl_json::obj(members)
}

fn strings<'a>(all: impl IntoIterator<Item = &'a str>) -> Value {
    Value::Array(all.into_iter().map(Value::from).collect())
}

/// `def`, the schema of the type `name`, in `defs` (made once, so a type may reach itself), and
/// a reference to it.
fn named(defs: &mut Defs, name: &str, def: impl FnOnce(&mut Defs) -> Value) -> Value {
    if !defs.contains_key(name) {
        defs.insert(name.into(), Value::Null);
        let made = def(defs);
        defs.insert(name.into(), made);
    }
    schema_of([("$ref", format!("#/$defs/{name}").into())])
}

fn object(v: &Value) -> Result<&BTreeMap<String, Value>, WireError> {
    v.as_object().map_or_else(|| expected("an object", v), Ok)
}

/// `v` as member `name` of `o`, left out when it is `null`.
fn put<T: Wire>(o: &mut BTreeMap<String, Value>, name: &str, v: &T) {
    let v = v.to_json();
    if !v.is_null() {
        o.insert(name.into(), v);
    }
}

/// Member `name` of `o`; a missing one reads as `null`.
fn get<T: Wire>(o: &BTreeMap<String, Value>, name: &str) -> Result<T, WireError> {
    match o.get(name) {
        Some(v) => T::from_json(v),
        None if T::NULLABLE => T::from_json(&Value::Null),
        None => Err(WireError::new("missing")),
    }
    .map_err(|e| e.within(name))
}

/// The schema of the field `of` reads: its name, its type's schema, and whether it is required.
fn field<S, T: Wire>(
    defs: &mut Defs,
    name: &'static str,
    _of: fn(&S) -> &T,
) -> (&'static str, Value, bool) {
    (name, T::schema(defs), !T::NULLABLE)
}

/// An object's schema from its fields, and its `kind` when it is an enum's variant.
fn fields(all: Vec<(&'static str, Value, bool)>, kind: Option<&str>) -> Value {
    let mut properties = BTreeMap::new();
    let mut required = Vec::new();
    if let Some(kind) = kind {
        properties.insert("kind".into(), schema_of([("const", kind.into())]));
        required.push("kind");
    }
    for (name, schema, needed) in all {
        properties.insert(name.into(), schema);
        if needed {
            required.push(name);
        }
    }
    schema_of([
        ("type", "object".into()),
        ("properties", Value::Object(properties)),
        ("required", strings(required)),
    ])
}

fn tagged(kind: &str, mut o: BTreeMap<String, Value>) -> Value {
    o.insert("kind".into(), kind.into());
    Value::Object(o)
}

fn kind(o: &BTreeMap<String, Value>) -> Result<&str, WireError> {
    let v = o.get("kind").unwrap_or(&Value::Null);
    v.as_str()
        .map_or_else(|| expected("a string", v), Ok)
        .map_err(|e| e.within("kind"))
}

/// The encoder, decoder and schema of a struct (`struct T { fields }`), an enum of bare
/// variants (`enum T { variants }`), or any other enum (`tagged T { variants }`, each variant
/// bare, `V(value)` or `V { fields }`).
macro_rules! wire {
    (struct $ty:ident { $($f:ident),* $(,)? }) => {
        impl Wire for $ty {
            fn to_json(&self) -> Value {
                let $ty { $($f),* } = self;
                let mut o = BTreeMap::new();
                $(put(&mut o, stringify!($f), $f);)*
                Value::Object(o)
            }
            fn from_json(v: &Value) -> Result<Self, WireError> {
                let o = object(v)?;
                Ok($ty { $($f: get(o, stringify!($f))?),* })
            }
            fn schema(defs: &mut Defs) -> Value {
                named(defs, stringify!($ty), |defs| {
                    fields(vec![$(field(defs, stringify!($f), |s: &$ty| &s.$f)),*], None)
                })
            }
        }
    };
    (enum $ty:ident { $($v:ident),* $(,)? }) => {
        impl Wire for $ty {
            fn to_json(&self) -> Value {
                match self { $($ty::$v => stringify!($v)),* }.into()
            }
            fn from_json(v: &Value) -> Result<Self, WireError> {
                match v.as_str() {
                    $(Some(stringify!($v)) => Ok($ty::$v),)*
                    Some(s) => Err(WireError::new(format!("no `{s}` in {}", stringify!($ty)))),
                    None => expected("a string", v),
                }
            }
            fn schema(defs: &mut Defs) -> Value {
                named(defs, stringify!($ty), |_| {
                    schema_of([
                        ("type", "string".into()),
                        ("enum", strings([$(stringify!($v)),*])),
                    ])
                })
            }
        }
    };
    (tagged $ty:ident { $($v:ident $(($x:ident))? $({ $($f:ident),* })?),* $(,)? }) => {
        #[allow(unreachable_patterns)]
        impl Wire for $ty {
            fn to_json(&self) -> Value {
                let me = self;
                match me { $($ty::$v { .. } => ()),* }
                $(wire!(@to me, $ty, $v $(($x))? $({ $($f),* })?);)*
                unreachable!("every variant is listed")
            }
            fn from_json(v: &Value) -> Result<Self, WireError> {
                let o = object(v)?;
                let kind = kind(o)?;
                $(if kind == stringify!($v) {
                    return Ok(wire!(@from o, $ty, $v $(($x))? $({ $($f),* })?));
                })*
                Err(WireError::new(format!("no `{kind}` in {}", stringify!($ty))).within("kind"))
            }
            fn schema(defs: &mut Defs) -> Value {
                named(defs, stringify!($ty), |defs| {
                    let variants = vec![$(wire!(@schema defs, $ty, $v $(($x))? $({ $($f),* })?)),*];
                    schema_of([("oneOf", Value::Array(variants))])
                })
            }
        }
    };
    (@to $me:ident, $ty:ident, $v:ident) => {
        if let $ty::$v = $me {
            return tagged(stringify!($v), BTreeMap::new());
        }
    };
    (@to $me:ident, $ty:ident, $v:ident ($x:ident)) => {
        if let $ty::$v($x) = $me {
            let mut o = BTreeMap::new();
            put(&mut o, "value", $x);
            return tagged(stringify!($v), o);
        }
    };
    (@to $me:ident, $ty:ident, $v:ident { $($f:ident),* }) => {
        if let $ty::$v { $($f),* } = $me {
            let mut o = BTreeMap::new();
            $(put(&mut o, stringify!($f), $f);)*
            return tagged(stringify!($v), o);
        }
    };
    (@from $o:ident, $ty:ident, $v:ident) => { $ty::$v };
    (@from $o:ident, $ty:ident, $v:ident ($x:ident)) => { $ty::$v(get($o, "value")?) };
    (@from $o:ident, $ty:ident, $v:ident { $($f:ident),* }) => {
        $ty::$v { $($f: get($o, stringify!($f))?),* }
    };
    (@schema $d:ident, $ty:ident, $v:ident) => { fields(vec![], Some(stringify!($v))) };
    (@schema $d:ident, $ty:ident, $v:ident ($x:ident)) => {
        fields(
            vec![field($d, "value", |e: &$ty| match e {
                $ty::$v($x) => $x,
                _ => unreachable!(),
            })],
            Some(stringify!($v)),
        )
    };
    (@schema $d:ident, $ty:ident, $v:ident { $($f:ident),* }) => {
        fields(
            vec![$(field($d, stringify!($f), |e: &$ty| match e {
                $ty::$v { $f, .. } => $f,
                _ => unreachable!(),
            })),*],
            Some(stringify!($v)),
        )
    };
}

impl Wire for bool {
    fn to_json(&self) -> Value {
        Value::Bool(*self)
    }
    fn from_json(v: &Value) -> Result<Self, WireError> {
        v.as_bool().map_or_else(|| expected("a boolean", v), Ok)
    }
    fn schema(_: &mut Defs) -> Value {
        schema_of([("type", "boolean".into())])
    }
}

/// An integer, within its type's range and JSON's `i64`: a `u64` past `i64::MAX` (no step
/// count, byte count or revision gets there) is written as `i64::MAX`.
macro_rules! integer {
    ($($t:ty),*) => {$(
        impl Wire for $t {
            fn to_json(&self) -> Value {
                Value::Int(i64::try_from(*self).unwrap_or(i64::MAX))
            }
            fn from_json(v: &Value) -> Result<Self, WireError> {
                match v {
                    Value::Int(i) => <$t>::try_from(*i).map_err(|_| {
                        WireError::new(format!("{i} is out of range for {}", stringify!($t)))
                    }),
                    _ => expected("an integer", v),
                }
            }
            fn schema(_: &mut Defs) -> Value {
                schema_of([
                    ("type", "integer".into()),
                    ("minimum", Value::Int(i64::try_from(<$t>::MIN).unwrap_or(i64::MIN))),
                    ("maximum", Value::Int(i64::try_from(<$t>::MAX).unwrap_or(i64::MAX))),
                ])
            }
        }
    )*};
}
integer!(u8, u32, i32, u64, usize);

fn string(v: &Value) -> Result<&str, WireError> {
    v.as_str().map_or_else(|| expected("a string", v), Ok)
}

fn string_schema() -> Value {
    schema_of([("type", "string".into())])
}

impl Wire for String {
    fn to_json(&self) -> Value {
        self.as_str().into()
    }
    fn from_json(v: &Value) -> Result<Self, WireError> {
        string(v).map(String::from)
    }
    fn schema(_: &mut Defs) -> Value {
        string_schema()
    }
}

impl Wire for Arc<str> {
    fn to_json(&self) -> Value {
        (**self).into()
    }
    fn from_json(v: &Value) -> Result<Self, WireError> {
        string(v).map(Arc::from)
    }
    fn schema(_: &mut Defs) -> Value {
        string_schema()
    }
}

/// A trap's code: a code of the diagnostic registry, or `internal` (`cpl_ir::Trap::code`).
impl Wire for &'static str {
    fn to_json(&self) -> Value {
        (*self).into()
    }
    fn from_json(v: &Value) -> Result<Self, WireError> {
        match string(v)? {
            "internal" => Ok("internal"),
            s => (cpl_diag::registry::lookup(s).map(|i| i.code.0))
                .ok_or_else(|| WireError::new(format!("`{s}` is no diagnostic code"))),
        }
    }
    fn schema(_: &mut Defs) -> Value {
        string_schema()
    }
}

impl Wire for FileId {
    fn to_json(&self) -> Value {
        self.path().into()
    }
    fn from_json(v: &Value) -> Result<Self, WireError> {
        string(v).map(FileId::new)
    }
    fn schema(_: &mut Defs) -> Value {
        string_schema()
    }
}

impl<T: Wire> Wire for Vec<T> {
    fn to_json(&self) -> Value {
        Value::Array(self.iter().map(Wire::to_json).collect())
    }
    fn from_json(v: &Value) -> Result<Self, WireError> {
        let Some(all) = v.as_array() else {
            return expected("an array", v);
        };
        (all.iter().enumerate())
            .map(|(i, v)| T::from_json(v).map_err(|e| e.within(i.to_string())))
            .collect()
    }
    fn schema(defs: &mut Defs) -> Value {
        schema_of([("type", "array".into()), ("items", T::schema(defs))])
    }
}

impl<T: Wire> Wire for Option<T> {
    const NULLABLE: bool = true;
    fn to_json(&self) -> Value {
        self.as_ref().map_or(Value::Null, Wire::to_json)
    }
    fn from_json(v: &Value) -> Result<Self, WireError> {
        match v {
            Value::Null => Ok(None),
            v => T::from_json(v).map(Some),
        }
    }
    fn schema(defs: &mut Defs) -> Value {
        let null = schema_of([("type", "null".into())]);
        schema_of([("anyOf", Value::Array(vec![T::schema(defs), null]))])
    }
}

impl<T: Wire> Wire for Box<T> {
    fn to_json(&self) -> Value {
        (**self).to_json()
    }
    fn from_json(v: &Value) -> Result<Self, WireError> {
        T::from_json(v).map(Box::new)
    }
    fn schema(defs: &mut Defs) -> Value {
        T::schema(defs)
    }
}

impl<A: Wire, B: Wire> Wire for (A, B) {
    fn to_json(&self) -> Value {
        Value::Array(vec![self.0.to_json(), self.1.to_json()])
    }
    fn from_json(v: &Value) -> Result<Self, WireError> {
        match v.as_array() {
            Some([a, b]) => Ok((
                A::from_json(a).map_err(|e| e.within("0"))?,
                B::from_json(b).map_err(|e| e.within("1"))?,
            )),
            _ => expected("an array of two", v),
        }
    }
    fn schema(defs: &mut Defs) -> Value {
        let items = vec![A::schema(defs), B::schema(defs)];
        schema_of([
            ("type", "array".into()),
            ("prefixItems", Value::Array(items)),
            ("minItems", Value::Int(2)),
            ("maxItems", Value::Int(2)),
        ])
    }
}

wire!(struct Span { start, end });
wire!(struct ItemPath { module, name, arity, nth });
wire!(tagged DeclKey {
    Item(path),
    TopValue { item, name },
    Local { item, name, binder },
    Param { fn_, name },
    Field { owner, name },
    Variant { owner, name },
    Generic { item, name },
    CtxField { ctx, name },
    Label { item, name, binder },
    Domain { item, name, binder },
    Module(name),
    Root(name),
    Decorator(name),
    Owned { owner, path },
});
wire!(struct DeclRef { key, revision, at, std });
wire!(struct CardParam { name, ty, default, text });
wire!(struct Fact { label, text });
wire!(struct Related { name, why });
wire!(struct CardField { name, ty, text });
wire!(struct CardMethod { name, params, cost, text });
wire!(struct CardFields { owner, args, rows, methods });
wire!(tagged CardMembers { Field, Fields(fields), Returns(fields) });
wire!(struct Card { short, summary, more, params, examples, facts, related, members });
wire!(struct Hover { range, title, ty, docs, card, notes, decl });
wire!(
    enum UseKind {
        Decl,
        Read,
        Write,
    }
);
wire!(struct Use { file, range, kind });
wire!(struct Edit { file, range, text });
wire!(tagged RenameError {
    NotInWorkspace,
    InvalidName,
    Conflict { at },
    Stale,
    Unchanged,
    Internal(message),
});
wire!(
    enum CompletionKind {
        Field,
        Method,
        Local,
        Param,
        TypeParam,
        Function,
        Constant,
        Type,
        Struct,
        Enum,
        Variant,
        Domain,
        Trait,
        Keyword,
    }
);
wire!(struct Foreign { lib, name });
wire!(struct Completion { label, kind, detail, insert, call_empty, edits, head, gives, docs, card, alias, sort });
wire!(struct Completions { items, truncated });
wire!(struct Signature { label, params, docs, active_param });
wire!(struct SignatureHelp { signatures, active_signature });
wire!(
    enum TokenKind {
        Keyword,
        Type,
        Function,
        Method,
        Property,
        Variable,
        Parameter,
        EnumMember,
        Domain,
        TypeParameter,
        Namespace,
        Decorator,
    }
);
wire!(struct TokenMods { declaration, readonly, mutable, default_library });
wire!(struct Highlight { range, kind, mods });
wire!(
    enum SymbolKind {
        Module,
        Function,
        Struct,
        Enum,
        Trait,
        TypeAlias,
        Constant,
        Impl,
        Field,
        Variant,
        Method,
    }
);
wire!(struct OutlineItem { name, kind, range, name_range, children });
wire!(
    enum FoldKind {
        Region,
        Comment,
    }
);
wire!(struct Fold { start_line, end_line, kind });
wire!(
    enum Depth {
        Syntax,
        Full,
    }
);
wire!(tagged Change {
    SetText { file, text },
    Remove { file },
});
wire!(struct Limits { steps, output });
wire!(struct RunInput { stdin, limits });
wire!(
    enum LimitKind {
        Steps,
        Depth,
    }
);
wire!(tagged RunEnd {
    Exit(code),
    Trap { code, message, at },
    Limit(kind),
    Cancelled,
});
wire!(struct RunResult { stdout, stderr, end, steps, truncated });

/// The schema of every type on the wire, as `crates/cpl-api/schema.json` holds it.
pub fn schema() -> Value {
    let mut defs = Defs::new();
    for add in [
        Change::schema,
        Depth::schema,
        Hover::schema,
        Use::schema,
        Edit::schema,
        RenameError::schema,
        Completions::schema,
        SignatureHelp::schema,
        Highlight::schema,
        OutlineItem::schema,
        Fold::schema,
        RunInput::schema,
        RunResult::schema,
    ] {
        add(&mut defs);
    }
    schema_of([
        (
            "$schema",
            "https://json-schema.org/draft/2020-12/schema".into(),
        ),
        ("title", "cpl-api".into()),
        (
            "version",
            Value::Array(vec![SCHEMA.0.into(), SCHEMA.1.into()]),
        ),
        ("$defs", Value::Object(defs)),
    ])
}

/// [`schema`] as written to `crates/cpl-api/schema.json`.
pub fn schema_text() -> String {
    cpl_json::to_string_pretty(&schema())
}

/// The ways `new` is not an additive change of `old` (core.md §8); none when it is one. A new
/// major version may change anything. Within one major, every type of `old` stays, an object
/// keeps every field with its schema and its required fields exactly (a new field is optional),
/// an enum keeps exactly its variants, and any change raises the minor version.
pub fn breaks(old: &Value, new: &Value) -> Vec<String> {
    let version = |v: &Value| match v.get("version").and_then(Value::as_array) {
        Some([major, minor]) => major.as_u64().zip(minor.as_u64()),
        _ => None,
    };
    let (Some(was), Some(now)) = (version(old), version(new)) else {
        return vec!["`version` is not [major, minor]".into()];
    };
    if now.0 > was.0 {
        return Vec::new();
    }
    if now < was {
        return vec![format!("the version goes down from {was:?} to {now:?}")];
    }
    let mut out = Vec::new();
    let empty = BTreeMap::new();
    let before = old
        .get("$defs")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let after = new
        .get("$defs")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    for (name, was) in before {
        match after.get(name) {
            Some(now) => widened(name, was, now, &mut out),
            None => out.push(format!("`{name}` is removed")),
        }
    }
    let rest = |v: &Value| {
        let mut o = v.as_object().cloned().unwrap_or_default();
        o.remove("$defs");
        o.remove("version");
        o
    };
    if rest(old) != rest(new) {
        out.push("the schema's own members change".into());
    }
    if out.is_empty() && old != new && now.1 == was.1 {
        out.push(format!(
            "the schema changes, so its minor version must rise past {}",
            was.1
        ));
    }
    out
}

/// Each way the schema `now` at `at` does not take every value `was` did with the same meaning.
fn widened(at: &str, was: &Value, now: &Value, out: &mut Vec<String>) {
    if was == now {
        return;
    }
    let (Some(was), Some(now)) = (was.as_object(), now.as_object()) else {
        return out.push(format!("{at} changes"));
    };
    let keys: std::collections::BTreeSet<&String> = was.keys().chain(now.keys()).collect();
    for key in keys {
        let (a, b) = (was.get(key), now.get(key));
        match (key.as_str(), a, b) {
            (_, Some(a), Some(b)) if a == b => {}
            ("properties", Some(Value::Object(a)), Some(Value::Object(b))) => {
                for (name, a) in a {
                    match b.get(name) {
                        Some(b) => widened(&format!("{at}.{name}"), a, b, out),
                        None => out.push(format!("{at}.{name} is removed")),
                    }
                }
            }
            ("oneOf" | "anyOf" | "prefixItems", Some(Value::Array(a)), Some(Value::Array(b)))
                if a.len() == b.len() =>
            {
                for (i, (a, b)) in a.iter().zip(b).enumerate() {
                    widened(&format!("{at}.{key}[{i}]"), a, b, out);
                }
            }
            ("items", Some(a), Some(b)) => widened(&format!("{at}[]"), a, b, out),
            _ => out.push(format!("{at}: `{key}` changes")),
        }
    }
}

#[cfg(test)]
mod tests;
