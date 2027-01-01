//! Lint identity and level resolution shared with tools.
use super::Code;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Allow,
    Warn,
    Deny,
}

impl Level {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "allow" => Some(Self::Allow),
            "warn" => Some(Self::Warn),
            "deny" => Some(Self::Deny),
            _ => None,
        }
    }
}

pub struct Rule {
    pub code: Code,
    pub name: &'static str,
    pub group: &'static str,
}

pub const VAR_NEVER_REASSIGNED: Rule = Rule {
    code: Code("L0201"),
    name: "var_never_reassigned",
    group: "style",
};
pub const SHADOWS_TOP_LEVEL: Rule = Rule {
    code: Code("L0203"),
    name: "shadows_top_level",
    group: "style",
};
pub const REDUNDANT_ARG_NAME: Rule = Rule {
    code: Code("L0209"),
    name: "redundant_arg_name",
    group: "style",
};
pub const BUILT: &[Rule] = &[VAR_NEVER_REASSIGNED, SHADOWS_TOP_LEVEL, REDUNDANT_ARG_NAME];
