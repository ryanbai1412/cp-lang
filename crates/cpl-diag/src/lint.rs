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
pub const IS_IN_COND_HEADER: Rule = Rule {
    code: Code("L0207"),
    name: "is_in_cond_header",
    group: "style",
};
pub const DISCARDED_RESULT: Rule = Rule {
    code: Code("L0502"),
    name: "discarded_result",
    group: "idiom",
};
pub const BUILT: &[Rule] = &[
    VAR_NEVER_REASSIGNED,
    SHADOWS_TOP_LEVEL,
    IS_IN_COND_HEADER,
    REDUNDANT_ARG_NAME,
    DISCARDED_RESULT,
];
