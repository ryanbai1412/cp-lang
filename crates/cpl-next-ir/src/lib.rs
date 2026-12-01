//! The new pipeline's IR (contracts 4 and 5): the types every layer shares, the generic and
//! canonical IR, the linked program, and what each operation means. The checker, the
//! backends and the engines read it; it depends on nothing of theirs.
use cpl_next_base::{build, ids, msg, sym};
pub mod facts;
pub mod ir;
pub mod last;
pub mod layout;
pub mod ops;
pub mod opt;
pub mod order;
pub mod prim;
pub mod prog;
pub mod run;
pub mod ty;
pub mod verify;
pub mod whole;
