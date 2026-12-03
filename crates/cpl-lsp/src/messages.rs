//! The `messages` transport (lsp.md 1): one JSON-RPC message in as text, the messages it causes
//! out as one JSON array, for a host that frames messages itself (the browser's worker).
use crate::Server;
use cpl_json::Value;

/// `handle` on one message's text; a message that is not JSON gets a parse error reply.
pub fn handle(server: &mut Server, msg: &str) -> String {
    let out = match cpl_json::parse(msg) {
        Ok(m) => server.handle(&m),
        Err(e) => vec![cpl_json::obj([
            ("jsonrpc", "2.0".into()),
            ("id", Value::Null),
            (
                "error",
                cpl_json::obj([
                    ("code", Value::Int(-32700)),
                    ("message", e.to_string().into()),
                ]),
            ),
        ])],
    };
    cpl_json::to_string(&Value::Array(out))
}

/// `tick`, its messages as one JSON array.
pub fn tick(server: &mut Server) -> String {
    cpl_json::to_string(&Value::Array(server.tick()))
}

/// What the next `tick` works on, `{method, uri, version, id}` (`id` null unless it answers a
/// request), or `null` (`Server::next`).
pub fn next(server: &Server) -> String {
    let work = server.next().map_or(Value::Null, |w| {
        cpl_json::obj([
            ("method", w.method.into()),
            ("uri", w.uri.into()),
            ("version", Value::Int(w.version.into())),
            ("id", w.id.cloned().unwrap_or(Value::Null)),
        ])
    });
    cpl_json::to_string(&work)
}
