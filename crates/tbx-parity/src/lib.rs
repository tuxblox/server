#![allow(clippy::doc_markdown)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::missing_panics_doc)]

use std::collections::BTreeMap;

/// Headers whose difference is framing or clock, not contract.
const EXEMPT: [&str; 5] = [
    "date",
    "connection",
    "keep-alive",
    "transfer-encoding",
    "content-length",
];

/// One answer, reduced to what is worth comparing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Difference {
    Status {
        old: u16,
        new: u16,
    },
    HeaderMissing {
        name: String,
        old: String,
    },
    HeaderAdded {
        name: String,
        new: String,
    },
    HeaderChanged {
        name: String,
        old: String,
        new: String,
    },
    Body {
        old: String,
        new: String,
    },
}

#[must_use]
pub fn normalise_instants(body: &[u8]) -> Vec<u8> {
    const MARKER: &[u8] = b"<instant>";
    const LEN: usize = 24;

    let mut out = Vec::with_capacity(body.len());
    let mut i = 0;
    while i < body.len() {
        if i + LEN <= body.len() && is_instant(&body[i..i + LEN]) {
            out.extend_from_slice(MARKER);
            i += LEN;
        } else {
            out.push(body[i]);
            i += 1;
        }
    }
    out
}

/// True for exactly the shape toISOString produces.
fn is_instant(w: &[u8]) -> bool {
    const DIGITS: [usize; 17] = [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18, 20, 21, 22];
    const SEPARATORS: [(usize, u8); 7] = [
        (4, b'-'),
        (7, b'-'),
        (10, b'T'),
        (13, b':'),
        (16, b':'),
        (19, b'.'),
        (23, b'Z'),
    ];
    DIGITS.iter().all(|&i| w[i].is_ascii_digit()) && SEPARATORS.iter().all(|&(i, c)| w[i] == c)
}

#[must_use]
pub fn comparable(status: u16, headers: &[(String, String)], body: &[u8]) -> Answer {
    let headers = headers
        .iter()
        .map(|(name, value)| (name.to_ascii_lowercase(), value.clone()))
        .filter(|(name, _)| !EXEMPT.contains(&name.as_str()))
        .collect();
    Answer {
        status,
        headers,
        body: normalise_instants(body),
    }
}

/// Every way the two answers disagree. Empty means parity.
#[must_use]
pub fn compare(old: &Answer, new: &Answer) -> Vec<Difference> {
    let mut out = Vec::new();

    if old.status != new.status {
        out.push(Difference::Status {
            old: old.status,
            new: new.status,
        });
    }
    for (name, old_value) in &old.headers {
        match new.headers.get(name) {
            None => out.push(Difference::HeaderMissing {
                name: name.clone(),
                old: old_value.clone(),
            }),
            Some(new_value) if new_value != old_value => out.push(Difference::HeaderChanged {
                name: name.clone(),
                old: old_value.clone(),
                new: new_value.clone(),
            }),
            Some(_) => {}
        }
    }
    for (name, new_value) in &new.headers {
        if !old.headers.contains_key(name) {
            out.push(Difference::HeaderAdded {
                name: name.clone(),
                new: new_value.clone(),
            });
        }
    }
    if old.body != new.body {
        out.push(Difference::Body {
            old: String::from_utf8_lossy(&old.body).into_owned(),
            new: String::from_utf8_lossy(&new.body).into_owned(),
        });
    }
    out
}

#[derive(Debug, Clone)]
pub struct Case {
    pub name: String,
    pub request: String,
}

#[must_use]
pub fn parse_response(raw: &[u8]) -> Option<Answer> {
    // The first blank line only. A body may contain the same sequence.
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let (head, rest) = raw.split_at(split);
    let body = &rest[4..];

    let head = std::str::from_utf8(head).ok()?;
    let mut lines = head.split("\r\n");
    let status = lines
        .next()?
        .strip_prefix("HTTP/1.1 ")
        .or_else(|| head.strip_prefix("HTTP/1.0 "))?
        .split(' ')
        .next()?
        .parse()
        .ok()?;

    let headers: Vec<(String, String)> = lines
        .filter_map(|line| {
            let (name, value) = line.split_once(':')?;
            Some((name.trim().to_owned(), value.trim().to_owned()))
        })
        .collect();

    Some(comparable(status, &headers, body))
}

pub fn fetch(addr: std::net::SocketAddr, request: &str) -> std::io::Result<Vec<u8>> {
    use std::io::{Read, Write};

    let mut socket = std::net::TcpStream::connect(addr)?;
    socket.write_all(request.as_bytes())?;
    socket.flush()?;
    let mut raw = Vec::new();
    socket.read_to_end(&mut raw)?;
    Ok(raw)
}

pub fn run(
    old: std::net::SocketAddr,
    new: std::net::SocketAddr,
    corpus: &[Case],
) -> std::io::Result<Vec<(String, Vec<Difference>)>> {
    let mut failures = Vec::new();
    for case in corpus {
        let a = parse_response(&fetch(old, &case.request)?);
        let b = parse_response(&fetch(new, &case.request)?);
        let differences = match (a, b) {
            (None, None) => Vec::new(),
            (Some(a), Some(b)) => compare(&a, &b),
            // One answered and the other did not. Status 0 stands for no response at all.
            (Some(a), None) => vec![Difference::Status {
                old: a.status,
                new: 0,
            }],
            (None, Some(b)) => vec![Difference::Status {
                old: 0,
                new: b.status,
            }],
        };
        if !differences.is_empty() {
            failures.push((case.name.clone(), differences));
        }
    }
    Ok(failures)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hdrs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect()
    }

    fn answer(status: u16, pairs: &[(&str, &str)], body: &str) -> Answer {
        comparable(status, &hdrs(pairs), body.as_bytes())
    }

    #[test]
    fn identical_answers_have_no_differences() {
        let a = answer(403, &[("Content-Type", "application/json")], "{}");
        let b = answer(403, &[("Content-Type", "application/json")], "{}");
        assert_eq!(compare(&a, &b), vec![]);
    }

    #[test]
    fn header_order_and_casing_are_not_differences() {
        let a = answer(
            200,
            &[
                ("Content-Type", "text/plain"),
                ("Cache-Control", "max-age=300"),
            ],
            "x",
        );
        let b = answer(
            200,
            &[
                ("cache-control", "max-age=300"),
                ("CONTENT-TYPE", "text/plain"),
            ],
            "x",
        );
        assert_eq!(compare(&a, &b), vec![]);
    }

    #[test]
    fn the_clock_and_the_framing_are_exempt() {
        let a = answer(
            200,
            &[
                ("Date", "Thu, 01 Jan 1970 00:00:00 GMT"),
                ("Connection", "close"),
            ],
            "x",
        );
        let b = answer(
            200,
            &[
                ("Date", "Fri, 02 Jan 1970 00:00:00 GMT"),
                ("Transfer-Encoding", "chunked"),
            ],
            "x",
        );
        assert_eq!(compare(&a, &b), vec![]);
    }

    #[test]
    fn a_changed_status_is_a_difference() {
        let a = answer(403, &[], "");
        let b = answer(404, &[], "");
        assert_eq!(
            compare(&a, &b),
            vec![Difference::Status { old: 403, new: 404 }]
        );
    }

    #[test]
    fn an_added_allow_header_is_a_difference() {
        // The failure this whole harness exists to catch.
        let a = answer(403, &[("Content-Type", "application/json")], "{}");
        let b = answer(
            403,
            &[("Content-Type", "application/json"), ("Allow", "GET, HEAD")],
            "{}",
        );
        assert_eq!(
            compare(&a, &b),
            vec![Difference::HeaderAdded {
                name: "allow".to_owned(),
                new: "GET, HEAD".to_owned()
            }]
        );
    }

    #[test]
    fn a_dropped_cache_policy_is_a_difference() {
        let a = answer(200, &[("Cache-Control", "max-age=300")], "x");
        let b = answer(200, &[], "x");
        assert_eq!(
            compare(&a, &b),
            vec![Difference::HeaderMissing {
                name: "cache-control".to_owned(),
                old: "max-age=300".to_owned()
            }]
        );
    }

    #[test]
    fn a_changed_cache_policy_is_a_difference() {
        let a = answer(200, &[("Cache-Control", "max-age=300")], "x");
        let b = answer(200, &[("Cache-Control", "max-age=31536000")], "x");
        assert_eq!(compare(&a, &b).len(), 1);
    }

    #[test]
    fn a_timestamp_in_the_body_is_not_a_difference() {
        let a = answer(
            403,
            &[],
            r#"{"reason":"Forbidden","cacheUTC":"2000-01-01T00:00:00.000Z"}"#,
        );
        let b = answer(
            403,
            &[],
            r#"{"reason":"Forbidden","cacheUTC":"2000-01-01T00:00:01.500Z"}"#,
        );
        assert_eq!(compare(&a, &b), vec![]);
    }

    #[test]
    fn a_changed_body_around_a_timestamp_is_still_a_difference() {
        let a = answer(
            403,
            &[],
            r#"{"reason":"Forbidden","cacheUTC":"2000-01-01T00:00:00.000Z"}"#,
        );
        let b = answer(
            403,
            &[],
            r#"{"reason":"Nope","cacheUTC":"2000-01-01T00:00:00.000Z"}"#,
        );
        assert_eq!(compare(&a, &b).len(), 1);
    }

    #[test]
    fn normalising_leaves_a_body_without_a_timestamp_alone() {
        assert_eq!(
            normalise_instants(b"403 Forbidden"),
            b"403 Forbidden".to_vec()
        );
    }

    #[test]
    fn normalising_replaces_every_instant_not_just_the_first() {
        let out = normalise_instants(
            br#"{"a":"2000-01-01T00:00:00.000Z","b":"2000-01-02T00:00:00.000Z"}"#,
        );
        let text = String::from_utf8(out).unwrap();
        assert!(!text.contains("2000-01-01"), "{text}");
        assert!(!text.contains("2000-01-02"), "{text}");
    }

    const RAW: &[u8] = b"HTTP/1.1 403 Forbidden\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: 35\r\nConnection: close\r\n\r\n{\"error\":403,\"message\":\"Forbidden\"}";

    #[test]
    fn a_response_splits_into_status_headers_and_body() {
        let a = parse_response(RAW).unwrap();
        assert_eq!(a.status, 403);
        assert_eq!(a.headers["content-type"], "application/json; charset=utf-8");
        assert_eq!(a.body, br#"{"error":403,"message":"Forbidden"}"#.to_vec());
    }

    #[test]
    fn parsing_drops_the_exempt_headers() {
        let a = parse_response(RAW).unwrap();
        assert!(!a.headers.contains_key("connection"));
        assert!(!a.headers.contains_key("content-length"));
    }

    #[test]
    fn a_connection_that_answered_nothing_is_not_a_response() {
        assert!(parse_response(b"").is_none());
        assert!(parse_response(b"not http at all").is_none());
    }

    #[test]
    fn a_body_containing_the_header_separator_survives_intact() {
        let raw = b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\nfirst\r\n\r\nsecond";
        let a = parse_response(raw).unwrap();
        assert_eq!(a.body, b"first\r\n\r\nsecond".to_vec());
    }

    #[test]
    fn two_servers_answering_alike_report_nothing() {
        let a = parse_response(RAW).unwrap();
        let b = parse_response(RAW).unwrap();
        assert_eq!(compare(&a, &b), vec![]);
    }
}
