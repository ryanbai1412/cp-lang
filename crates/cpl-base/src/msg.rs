//! A diagnostic as a layer reports it: a place inside an item (contract 1) and what it
//! says, a refusal as its [`Unbuilt`] feature.
use crate::ids::SourceId;
use crate::unbuilt::Unbuilt;
use cpl_diag::Code;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Msg {
    /// `None`: the layer does not know where yet.
    pub at: Option<SourceId>,
    /// The library module it is from, when it has no place yet.
    pub module: Option<String>,
    /// The layer that found it, when another layer reports it.
    pub layer: Option<&'static str>,
    /// The feature not built, when it is a refusal; `text` is then empty.
    pub refusal: Option<Unbuilt>,
    /// The rule a verdict says the program breaks; `INTERNAL` when the pipeline is at fault.
    pub code: Code,
    /// What a verdict says.
    pub text: String,
    /// What to write instead, when the layer knows.
    pub help: Option<String>,
    /// More that is true of it, each said on its own line.
    pub notes: Vec<String>,
    /// Other places that explain it.
    pub labels: Vec<(SourceId, String)>,
    /// Edits that would make the program what was likely meant.
    pub fixes: Vec<Fix>,
    /// The compiler line that made it, so a wrong diagnostic names the rule that fired.
    pub origin: Origin,
}

/// Where in the compiler a diagnostic was made (rustc's `-Z track-diagnostics`). It never
/// tells two diagnostics apart: every origin is equal to every other.
#[derive(Clone, Copy, Debug)]
pub struct Origin(pub &'static core::panic::Location<'static>);

impl Origin {
    /// The caller's line; a helper that makes diagnostics marks itself `#[track_caller]`.
    #[track_caller]
    pub fn here() -> Origin {
        Origin(core::panic::Location::caller())
    }
}

impl PartialEq for Origin {
    fn eq(&self, _: &Origin) -> bool {
        true
    }
}
impl Eq for Origin {}
impl PartialOrd for Origin {
    fn partial_cmp(&self, o: &Origin) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Origin {
    fn cmp(&self, _: &Origin) -> std::cmp::Ordering {
        std::cmp::Ordering::Equal
    }
}

/// An edit set that makes the program what was likely meant: apply them all.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Fix {
    pub title: String,
    pub edits: Vec<(SourceId, String)>,
}
cpl_persist::persist!(Fix { title, edits });

impl Msg {
    /// `m` placed at `at`. A message made through `Into` (a refusal) takes its origin from
    /// here, since the std blanket `into` hides the line that asked for it.
    #[track_caller]
    pub fn at(at: SourceId, m: impl Into<Msg>) -> Msg {
        let m = m.into();
        let ours = m.origin.0.file().starts_with("crates/");
        let origin = if ours { m.origin } else { Origin::here() };
        Msg {
            at: Some(at),
            origin,
            ..m
        }
    }
    /// A library's message with no place yet names the module it is from.
    pub fn in_module(self, module: &str) -> Msg {
        match self.at {
            Some(_) => self,
            None => Msg {
                module: Some(module.to_string()),
                ..self
            },
        }
    }
}

impl Msg {
    /// The program breaks the rule `code` names.
    #[track_caller]
    pub fn verdict(code: Code, text: impl Into<String>) -> Msg {
        Msg {
            code,
            ..Msg::internal(text)
        }
    }
}

impl Msg {
    /// The pipeline is at fault, not the program: no rule names it.
    #[track_caller]
    pub fn internal(text: impl Into<String>) -> Msg {
        Msg {
            at: None,
            module: None,
            layer: None,
            refusal: None,
            code: cpl_diag::codes::INTERNAL,
            text: text.into(),
            help: None,
            notes: Vec::new(),
            labels: Vec::new(),
            fixes: Vec::new(),
            origin: Origin::here(),
        }
    }
}

impl From<Unbuilt> for Msg {
    #[track_caller]
    fn from(u: Unbuilt) -> Msg {
        Msg {
            refusal: Some(u),
            ..Msg::internal("")
        }
    }
}

/// Which layer reported a diagnostic.
/// In pipeline order: a program's diagnostics are listed layer by layer.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Stage {
    Syntax,
    Decls,
    Check,
    Own,
    Lower,
    Link,
}

impl Stage {
    pub fn name(self) -> &'static str {
        match self {
            Stage::Syntax => "syntax",
            Stage::Decls => "decls",
            Stage::Check => "check",
            Stage::Own => "own",
            Stage::Lower => "lower",
            Stage::Link => "link",
        }
    }
}

/// Where, its code and what it says; a refusal names the feature instead.
impl crate::show::Show for Msg {
    fn show(&self, names: &dyn crate::show::Names, out: &mut crate::show::Shown) {
        use crate::log::Val;
        self.at.show(names, out);
        out.field("code", Val::Str(self.code.0));
        match &self.refusal {
            Some(r) => out.field("refusal", Val::Text(r.to_string())),
            None => out.field("text", Val::Text(self.text.clone())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_msg_records_the_line_that_made_it_but_compares_without_it() {
        let (a, line) = (Msg::internal("x"), line!());
        let b = Msg::internal("x");
        assert!(a.origin.0.file().ends_with("msg.rs"));
        assert_eq!(a.origin.0.line(), line);
        assert_ne!(b.origin.0.line(), line);
        assert_eq!(a, b);
    }
}

/// The layers a message can name: a written one reads back as its name here.
const LAYERS: [&str; 1] = ["db"];

// A message is written without its origin, which tells no two apart: one read back has the
// reader's.
cpl_persist::__if_encode! {
    impl cpl_persist::Encode for Msg {
        fn encode(&self, cx: &mut cpl_persist::EncodeCx) {
            cpl_persist::Encode::encode(&self.at, cx);
            cpl_persist::Encode::encode(&self.module, cx);
            cpl_persist::Encode::encode(&self.layer.map(str::to_string), cx);
            cpl_persist::Encode::encode(&self.refusal, cx);
            cpl_persist::Encode::encode(&self.code, cx);
            cpl_persist::Encode::encode(&self.text, cx);
            cpl_persist::Encode::encode(&self.help, cx);
            cpl_persist::Encode::encode(&self.notes, cx);
            cpl_persist::Encode::encode(&self.labels, cx);
            cpl_persist::Encode::encode(&self.fixes, cx);
        }
    }
}

impl cpl_persist::Decode for Msg {
    fn decode(cx: &mut cpl_persist::DecodeCx<'_>) -> Result<Self, cpl_persist::Bad> {
        use cpl_persist::Decode;
        let at = Decode::decode(cx)?;
        let module = Decode::decode(cx)?;
        let layer = match Option::<String>::decode(cx)? {
            None => None,
            Some(l) => match LAYERS.iter().find(|k| **k == l) {
                Some(k) => Some(*k),
                None => return Err(cx.bad("a message's layer is not one this build has")),
            },
        };
        Ok(Msg {
            at,
            module,
            layer,
            refusal: Decode::decode(cx)?,
            code: Decode::decode(cx)?,
            text: Decode::decode(cx)?,
            help: Decode::decode(cx)?,
            notes: Decode::decode(cx)?,
            labels: Decode::decode(cx)?,
            fixes: Decode::decode(cx)?,
            origin: Origin::here(),
        })
    }
}

#[cfg(test)]
mod persisted {
    use super::*;

    fn msg(layer: Option<&'static str>) -> Msg {
        Msg {
            at: None,
            module: Some("std.x".into()),
            layer,
            refusal: Some(Unbuilt::Decorator { name: "d".into() }),
            code: cpl_diag::codes::INTERNAL,
            text: "t".into(),
            help: Some("h".into()),
            notes: vec!["n".into()],
            labels: vec![],
            fixes: vec![Fix {
                title: "f".into(),
                edits: vec![],
            }],
            origin: Origin::here(),
        }
    }

    #[test]
    fn a_message_reads_back_and_a_layer_this_build_lacks_is_refused() {
        let m = msg(Some("db"));
        let bytes = cpl_persist::single(m.clone()).unwrap();
        assert_eq!(cpl_persist::read_single::<Msg>(&bytes).unwrap(), Some(m));
        let bytes = cpl_persist::single(msg(Some("gone"))).unwrap();
        assert!(cpl_persist::read_single::<Msg>(&bytes).is_err());
    }
}
