//! The exports of the `.wasm` file (plan/next/design/editor/web.md 3): the language server of
//! `cpl-lsp` behind plain functions over the module's memory, with no generated bindings.
//!
//! 1. `cpl_input(len)` returns where to write `len` bytes: one LSP message as UTF-8 JSON.
//! 2. `cpl_handle()` takes that message; `cpl_tick()` runs one unit of queued work;
//!    `cpl_idle()` is 1 when no work is queued. `cpl_allow_runs()` makes the instance serve
//!    `cpl/run`, which it refuses otherwise.
//! 3. After `cpl_handle` or `cpl_tick`, `cpl_output_ptr()` and `cpl_output_len()` say where
//!    the outgoing messages are: one JSON array.
//!
//! The module owns every buffer; a pointer is good until the next call. Built with
//! `panic = "abort"`, a compiler bug ends the call as a trap; its message is kept for
//! `cpl_panic_ptr()`/`cpl_panic_len()`, what the trapped tick was working on (JSON
//! `{method, uri, version, id}` or `null`) for `cpl_busy_ptr()`/`cpl_busy_len()`, and the host
//! answers request `id` with an internal error and makes a new instance (web.md 4).
use cpl_lsp::{messages, Server};
use std::cell::RefCell;

#[derive(Default)]
struct State {
    server: Server,
    input: Vec<u8>,
    output: String,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
    /// Apart from `STATE`, which a panicking call still has borrowed.
    static PANIC: RefCell<String> = const { RefCell::new(String::new()) };
    /// What the last `cpl_tick` set out to do, kept apart from `STATE` for the same reason.
    static BUSY: RefCell<String> = const { RefCell::new(String::new()) };
}

fn with(f: impl FnOnce(&mut State)) {
    #[cfg(target_family = "wasm")]
    {
        static HOOK: std::sync::Once = std::sync::Once::new();
        HOOK.call_once(|| {
            std::panic::set_hook(Box::new(|info| {
                PANIC.with(|p| *p.borrow_mut() = info.to_string());
            }));
        });
    }
    STATE.with(|s| f(&mut s.borrow_mut()));
}

/// Where to write the next message's `len` bytes.
#[no_mangle]
pub extern "C" fn cpl_input(len: u32) -> *mut u8 {
    let mut at = std::ptr::null_mut();
    with(|s| {
        s.input.clear();
        s.input.resize(len as usize, 0);
        at = s.input.as_mut_ptr();
    });
    at
}

#[no_mangle]
pub extern "C" fn cpl_handle() {
    with(|s| {
        let msg = String::from_utf8_lossy(&s.input).into_owned();
        s.output = messages::handle(&mut s.server, &msg);
    });
}

#[no_mangle]
pub extern "C" fn cpl_tick() {
    with(|s| {
        BUSY.with(|b| *b.borrow_mut() = messages::next(&s.server));
        s.output = messages::tick(&mut s.server);
    });
}

/// Lets this instance serve `cpl/run`: only the run worker calls it (web.md 3).
#[no_mangle]
pub extern "C" fn cpl_allow_runs() {
    with(|s| s.server.allow_runs());
}

#[no_mangle]
pub extern "C" fn cpl_idle() -> u32 {
    let mut idle = true;
    with(|s| idle = s.server.idle());
    idle as u32
}

#[no_mangle]
pub extern "C" fn cpl_output_ptr() -> *const u8 {
    let mut at = std::ptr::null();
    with(|s| at = s.output.as_ptr());
    at
}

#[no_mangle]
pub extern "C" fn cpl_output_len() -> u32 {
    let mut len = 0;
    with(|s| len = s.output.len() as u32);
    len
}

#[no_mangle]
pub extern "C" fn cpl_panic_ptr() -> *const u8 {
    PANIC.with(|p| p.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn cpl_panic_len() -> u32 {
    PANIC.with(|p| p.borrow().len() as u32)
}

#[no_mangle]
pub extern "C" fn cpl_busy_ptr() -> *const u8 {
    BUSY.with(|b| b.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn cpl_busy_len() -> u32 {
    BUSY.with(|b| b.borrow().len() as u32)
}

#[cfg(test)]
mod tests;
