//! The engine's operations: what compiled code is made of.

use super::*;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Op {
    Imm {
        d: Reg,
        v: u64,
    },
    /// The stack address of a register of this frame.
    Addr {
        d: Reg,
        s: Reg,
    },
    /// Words from register to register; what they own goes with them.
    Move {
        d: Reg,
        s: Reg,
        n: u32,
    },
    /// A copy of a place's value: it counts the storage it shares.
    Load {
        d: Reg,
        p: u32,
        lay: Lay,
    },
    /// One word of a place, not counted: the storage a read looks at.
    Peek {
        d: Reg,
        p: u32,
    },
    Drop {
        s: Reg,
        lay: Lay,
    },
    Text {
        d: Reg,
        t: u32,
    },
    /// A scalar operation, an ops row: `ops::kernel` chose how its registers' words are read
    /// (`I128`s are two words, low first) and `ops` computes it. `b` is unread for one operand.
    Row {
        op: Intr,
        k: ops::Kernel,
        d: Reg,
        a: Reg,
        b: Reg,
    },
    At {
        origin: u32,
    },
    /// The inlined calls running take `words` above this frame: the stack check their calls
    /// would make (`Stack::fits`).
    Fits {
        words: u64,
    },
    /// A call's origin starts running: `save` keeps the origin to go back to after it.
    Enter {
        origin: u32,
        save: Reg,
    },
    Call {
        c: u32,
    },
    Region {
        c: u32,
        body: u32,
        var: Reg,
        lend: bool,
        jumps: Jumps,
    },
    /// Hands the caller's region the value in `s`: an owned item replaces, and releases, the
    /// one its variable held; a lent one is only read.
    Yield {
        s: Reg,
        lay: Lay,
        owned: bool,
    },
    LendOut {
        p: u32,
        lay: Lay,
        /// A steered generator's item (`Hands::Steered`): leaving the loop stops it, as at a
        /// `Yield`.
        steered: bool,
    },
    Jump {
        t: u32,
    },
    JumpUnless {
        c: Reg,
        t: u32,
    },
    /// A comparison `Row` over `o`s and the jump its result decides, in one op: `d` is set as
    /// the row sets it, then the flow goes to `t` when it is `when`.
    CmpJump {
        op: Intr,
        o: ops::Operand,
        d: Reg,
        a: Reg,
        b: Reg,
        t: u32,
        when: bool,
    },
    JumpIf {
        c: Reg,
        t: u32,
    },
    Switch {
        c: Reg,
        table: u32,
    },
    Leave(Leave),
    Check {
        c: Reg,
        kind: CheckKind,
        origin: u32,
        msg: u32,
    },
    /// A machine row (`ops::MACHINE`) over the run's input, output and random stream, which
    /// `ops::machine` runs: its operand's register and kind, and the register of its value.
    Machine {
        op: Intr,
        d: Option<Reg>,
        a: Option<(Reg, ops::Operand)>,
    },
    Out {
        r: Reg,
        n: Reg,
        owned: bool,
        /// 1 for the output, 2 apart from it (`Intr::ErrOut`).
        fd: u8,
    },
    /// Traps R0401 with the first `n` characters of storage `r` (`Intr::Fail`).
    AssertFail {
        r: Reg,
        n: Reg,
    },
    ParseF64 {
        d: Reg,
        r: Reg,
        n: Reg,
        owned: bool,
    },
    /// Whether an event is showing a value now: the code that shows it places no events.
    Showing {
        d: Reg,
    },
    /// Where the output is now: the next event keeps what is written after it.
    Capture,
    Event {
        e: u32,
    },
    RawEmpty {
        d: Reg,
        elem: Lay,
    },
    RawNew {
        d: Reg,
        n: Reg,
        fill: Reg,
        elem: Lay,
    },
    /// Cell `i` of the storage whose handle is in `r`; `owned`: the handle is dropped after;
    /// `lent`: the cell is read as its bits, one more reader rather than one more holder.
    RawGet {
        d: Reg,
        r: Reg,
        i: Reg,
        elem: Lay,
        owned: bool,
        lent: bool,
    },
    RawSet {
        p: u32,
        i: Reg,
        x: Reg,
        elem: Lay,
    },
    /// Cell `i` of the storage at place `p`, moved to `d` and left unset.
    RawTake {
        d: Reg,
        p: u32,
        i: Reg,
        elem: Lay,
    },
    RawCap {
        d: Reg,
        n: Reg,
        elem: Lay,
    },
    Fail {
        rule: &'static str,
    },
    /// `n` words of the globals at stack address `a`, read and written.
    GetG {
        d: Reg,
        a: u32,
        n: u32,
    },
    PutG {
        a: u32,
        s: Reg,
        n: u32,
    },
    /// Replace the copied value's owned handles with independent handles.
    Retain {
        s: Reg,
        lay: Lay,
    },
    /// Words an inlined fn's owned locals start as.
    Zero {
        d: Reg,
        n: u32,
    },
    /// An inlined call is over: its origin is the caller's again.
    Restore {
        save: Reg,
    },
    /// A lent place's words move to an inlined fn's parameter, and back with `Put`.
    Take {
        d: Reg,
        p: u32,
        n: u32,
    },
    Put {
        p: u32,
        s: Reg,
        n: u32,
    },
}
