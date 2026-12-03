//! The ABI round trip, natively: a message in through `cpl_input`, messages out of the
//! output buffer.
use super::*;

fn send(msg: &str) -> String {
    let at = cpl_input(msg.len() as u32);
    // SAFETY: `cpl_input` returned a buffer of exactly `msg.len()` bytes.
    unsafe { std::ptr::copy_nonoverlapping(msg.as_ptr(), at, msg.len()) };
    cpl_handle();
    output()
}

fn output() -> String {
    let (at, len) = (cpl_output_ptr(), cpl_output_len() as usize);
    // SAFETY: the output buffer holds `len` bytes of UTF-8 until the next call.
    String::from_utf8(unsafe { std::slice::from_raw_parts(at, len) }.to_vec()).unwrap()
}

#[test]
fn a_document_with_an_error_publishes_it_after_ticks() {
    let init = send(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#);
    assert!(init.contains("\"positionEncoding\":\"utf-16\""), "{init}");
    send(r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#);
    let open = r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"untitled:a","languageId":"cpl","version":1,"text":"print(\"a\" + 1)\n"}}}"#;
    assert_eq!(send(open), "[]");
    let mut out = String::new();
    while cpl_idle() == 0 {
        cpl_tick();
        out += &output();
    }
    assert!(
        out.contains("publishDiagnostics") && out.contains("\"version\":1"),
        "{out}"
    );
}

#[test]
fn a_message_that_is_not_json_gets_a_parse_error() {
    assert!(send("{nope").contains("-32700"));
}
