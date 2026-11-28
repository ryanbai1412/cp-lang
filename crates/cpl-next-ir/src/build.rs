//! Facts about the build a program is checked for, passed down by the pipeline as plain data.

use cpl_contract::{Checks, Judge};

/// What a build is for, as checking reads it: its judge and the checks it keeps (contract 0).
#[derive(Clone, Debug)]
pub struct Build {
    pub judge: Option<Judge>,
    pub checks: Checks,
}
