//! The new pipeline's IR (contracts 4 and 5): the types every layer shares, the generic and
//! canonical IR, the linked program, and what each operation means. The checker, the
//! backends and the engines read it; it depends on nothing of theirs.
use cpl_base::{build, ids, msg, sym};
use cpl_ty::ty;
pub mod analysis;
pub mod census;
pub mod ir;
pub mod last;
pub mod layout;
mod named;
pub mod ops;
pub mod order;
pub mod prog;
pub mod run;
pub mod session;
pub mod show;
pub mod verify;
pub mod whole;
