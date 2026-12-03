//! Document URIs and the files they name (lsp.md 3), mapped both ways here and nowhere else.
//!
//! A `file:` URI names its decoded path: `file:///src/a%20b/x.cp` is `/src/a b/x.cp`,
//! `file:///c%3A/x.cp` is `c:/x.cp` (drive letter lowercased, as editors send it), and
//! `file://host/share/x.cp` is `//host/share/x.cp`. Any other URI (`untitled:Untitled-1`, a
//! virtual file system's) names itself: it has a scheme, so it never equals a path, and it is
//! its own program root. Std's files are relative (`std/graph.cp`), so no URI maps onto one.
use crate::doc::Doc;
use cpl_api::FileId;
use std::collections::BTreeMap;

/// The file `uri` names.
pub(crate) fn file_of(uri: &str) -> FileId {
    match path_of(uri) {
        Some(path) => FileId::new(&path),
        None => FileId::new(uri),
    }
}

/// The URI the client knows `file` by: an open document's own URI; std's module under
/// `std_root` (none when std's files are not the client's to open); a path's `file:` URI; or
/// the URI a non-file id is.
pub(crate) fn uri_of(
    file: &FileId,
    std: bool,
    std_root: Option<&str>,
    docs: &BTreeMap<String, Doc>,
) -> Option<String> {
    if let Some((uri, _)) = docs.iter().find(|(_, d)| d.file == *file) {
        return Some(uri.clone());
    }
    let path = file.path();
    if std {
        return std_root.map(|root| format!("{root}{path}"));
    }
    if let Some(drive) = drive(path) {
        return Some(format!("file:///{drive}{}", encode(&path[2..])));
    }
    if path.starts_with('/') {
        return Some(format!("file://{}", encode(path)));
    }
    Some(path.to_string())
}

/// The URI the client knows library root `root` by: std's directory under `std_root`
/// (`file:///std/`), whose page is std's docs index. None for a root that is not std, and for
/// std when its files are not the client's to open.
pub(crate) fn root_uri(root: &str, std: bool, std_root: Option<&str>) -> Option<String> {
    std_root.filter(|_| std).map(|r| format!("{r}{root}/"))
}

/// The decoded path of a `file:` URI; `None` for another scheme or a path that does not
/// decode to UTF-8.
fn path_of(uri: &str) -> Option<String> {
    let scheme = uri.get(..5)?;
    if !scheme.eq_ignore_ascii_case("file:") {
        return None;
    }
    let rest = &uri[5..];
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let path = match rest.strip_prefix("//") {
        Some(after) => {
            let (host, path) = after.split_at(after.find('/').unwrap_or(after.len()));
            if host.is_empty() || host.eq_ignore_ascii_case("localhost") {
                path.to_string()
            } else {
                format!("//{}{path}", decode(host)?)
            }
        }
        None => rest.to_string(),
    };
    let path = decode(&path)?;
    let lettered = path.strip_prefix('/').and_then(|p| Some((drive(p)?, p)));
    Some(match lettered {
        Some((d, p)) => format!("{d}{}", &p[2..]),
        None => path,
    })
}

/// A path's drive (`c:`), lowercased, when it starts with one and a `/` or nothing follows.
fn drive(path: &str) -> Option<String> {
    let b = path.as_bytes();
    let lettered = b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':';
    (lettered && (b.len() == 2 || b[2] == b'/'))
        .then(|| format!("{}:", (b[0] as char).to_ascii_lowercase()))
}

/// `%XX` escapes decoded; a `%` not followed by two hex digits stays as written.
fn decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |j: usize| b.get(j).and_then(|c| (*c as char).to_digit(16));
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(hi), Some(lo)) => {
                out.push((hi * 16 + lo) as u8);
                i += 3;
            }
            (c, _, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// A path as a URI's path: every byte but unreserved ones and `/` percent-encoded.
fn encode(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for &c in path.as_bytes() {
        if c.is_ascii_alphanumeric() || b"-._~/".contains(&c) {
            out.push(c as char);
        } else {
            out.push_str(&format!("%{c:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(uri: &str) -> String {
        file_of(uri).path().to_string()
    }

    #[test]
    fn file_uris_name_their_decoded_paths() {
        assert_eq!(path("file:///work/a.cp"), "/work/a.cp");
        assert_eq!(
            path("file:///work/my%20dir/a%2Bb.cp"),
            "/work/my dir/a+b.cp"
        );
        assert_eq!(path("file:///caf%C3%A9/%E4%B8%AD.cp"), "/café/中.cp");
        assert_eq!(path("FILE://localhost/a.cp"), "/a.cp");
        assert_eq!(path("file:///c%3A/Users/a.cp"), "c:/Users/a.cp");
        assert_eq!(path("file:///C:/Users/a.cp"), "c:/Users/a.cp");
        assert_eq!(path("file://server/share/a.cp"), "//server/share/a.cp");
        assert_eq!(path("file:///a.cp?x#y"), "/a.cp");
        assert_eq!(path("file:///100%25/50%/a.cp"), "/100%/50%/a.cp");
    }

    #[test]
    fn other_uris_name_themselves() {
        assert_eq!(path("untitled:Untitled-1"), "untitled:Untitled-1");
        assert_eq!(path("vscode-vfs://github/a.cp"), "vscode-vfs://github/a.cp");
        assert_eq!(
            path("file:///%FF.cp"),
            "file:///%FF.cp",
            "not UTF-8 once decoded"
        );
    }

    #[test]
    fn std_maps_under_its_root_and_only_where_the_client_can_open_it() {
        let docs = BTreeMap::new();
        let graph = FileId::new("std/graph.cp");
        let web = uri_of(&graph, true, Some("file:///"), &docs);
        assert_eq!(web.as_deref(), Some("file:///std/graph.cp"));
        assert_eq!(uri_of(&graph, true, None, &docs), None);
    }

    #[test]
    fn an_open_document_keeps_the_uri_the_client_sent() {
        let uri = "file:///C%3A/x/a.cp";
        let docs = BTreeMap::from([(uri.to_string(), Doc::new(file_of(uri), 1, "".into()))]);
        assert_eq!(
            uri_of(&file_of(uri), false, None, &docs).as_deref(),
            Some(uri)
        );
    }

    /// `lsp.uri-roundtrip`: for every path, URI to file and back to URI to file is the
    /// identity, over generated paths of awkward characters, drives and UNC hosts.
    #[test]
    fn every_path_round_trips_through_its_uri() {
        let docs = BTreeMap::new();
        let alphabet: Vec<char> = "ab/ /%#?+:;@&=$,!~'()[]é中😀\\-._".chars().collect();
        let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
        let mut next = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        for _ in 0..5000 {
            let len = next(12);
            let tail: String = (0..len).map(|_| alphabet[next(alphabet.len())]).collect();
            let start = ["/", "c:/", "//host/", "/x/"][next(4)];
            let p = format!("{start}{tail}");
            let file = FileId::new(&p);
            let uri = uri_of(&file, false, None, &docs).unwrap();
            assert!(uri.starts_with("file://"), "{p:?} -> {uri}");
            assert_eq!(file_of(&uri), file, "{p:?} -> {uri}");
            let again = uri_of(&file_of(&uri), false, None, &docs).unwrap();
            assert_eq!(again, uri);
        }
    }
}
