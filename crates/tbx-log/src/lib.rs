#![allow(clippy::doc_markdown)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::missing_panics_doc)]

use std::net::IpAddr;

pub const UNKNOWN_IP: &str = "Unknown IP";
pub const UNKNOWN_AGENT: &str = "Unknown Agent";

#[must_use]
pub fn client_ip(x_real_ip: Option<&str>, peer: Option<IpAddr>) -> String {
    if let Some(raw) = x_real_ip
        && raw.parse::<IpAddr>().is_ok()
    {
        return raw.to_owned();
    }
    peer.map_or_else(|| UNKNOWN_IP.to_owned(), |p| p.to_string())
}

#[derive(Debug, Clone, Copy)]
pub struct Served<'a> {
    pub service: &'a str,
    pub time_hms: &'a str,
    pub date_ymd: &'a str,
    pub ip: &'a str,
    pub user_agent: &'a str,
    pub method: &'a str,
    pub url: &'a str,
    pub status: u16,
}

#[must_use]
pub fn traffic_line(r: &Served<'_>) -> String {
    let Served {
        service,
        time_hms,
        date_ymd,
        ip,
        user_agent,
        method,
        url,
        status,
    } = *r;
    format!(
        "<< {service} | {time_hms} >> [{date_ymd}] [{ip}] [{user_agent}] {method} {url}: {status}"
    )
}

#[must_use]
pub fn session_filename(service: &str, stamp: &str) -> String {
    format!("{service}-{stamp}.log")
}

#[must_use]
pub fn session_header(started_iso: &str) -> String {
    format!("<< Log Session Started at {started_iso} >>")
}

#[derive(Debug, Default)]
pub struct Buffer {
    lines: Vec<String>,
}

impl Buffer {
    #[must_use]
    pub fn new() -> Self {
        Buffer::default()
    }

    pub fn push(&mut self, line: String) {
        self.lines.push(line);
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn take(&mut self) -> Option<String> {
        if self.lines.is_empty() {
            return None;
        }
        let out = self.lines.join("\n") + "\n";
        self.lines.clear();
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_carries_every_field_in_order() {
        let line = traffic_line(&Served {
            service: "ConfigDelivery",
            time_hms: "01:02:03",
            date_ymd: "2000-01-01",
            ip: "192.0.2.1",
            user_agent: "TuxBlox/0.0.0",
            method: "GET",
            url: "/v1/roblox/client-version/live/history",
            status: 200,
        });
        assert_eq!(
            line,
            "<< ConfigDelivery | 01:02:03 >> [2000-01-01] [192.0.2.1] [TuxBlox/0.0.0] GET /v1/roblox/client-version/live/history: 200"
        );
    }

    // Addresses below come from the ranges reserved for documentation, never routable.

    #[test]
    fn a_real_ip_header_wins_over_the_peer() {
        let peer: IpAddr = "192.0.2.1".parse().unwrap();
        assert_eq!(client_ip(Some("203.0.113.7"), Some(peer)), "203.0.113.7");
    }

    #[test]
    fn a_header_that_is_not_an_address_falls_back_to_the_peer() {
        let peer: IpAddr = "192.0.2.1".parse().unwrap();
        // A spoofed or mangled header must not become a log entry.
        for bad in ["not-an-ip", "", "203.0.113.7, 192.0.2.1", "<script>"] {
            assert_eq!(
                client_ip(Some(bad), Some(peer)),
                "192.0.2.1",
                "accepted {bad:?}"
            );
        }
    }

    #[test]
    fn with_neither_the_line_still_has_an_address_field() {
        assert_eq!(client_ip(None, None), UNKNOWN_IP);
    }

    #[test]
    fn an_ipv6_peer_is_kept_as_written() {
        let peer: IpAddr = "2001:db8::1".parse().unwrap();
        assert_eq!(client_ip(None, Some(peer)), "2001:db8::1");
    }

    #[test]
    fn the_session_file_is_named_for_its_service_and_start() {
        assert_eq!(
            session_filename("GeneralTraffic", "01-01-2000-01-02-03"),
            "GeneralTraffic-01-01-2000-01-02-03.log"
        );
    }

    #[test]
    fn the_session_opens_with_the_line_that_marks_a_restart() {
        assert_eq!(
            session_header("2000-01-01T01:02:03.000Z"),
            "<< Log Session Started at 2000-01-01T01:02:03.000Z >>"
        );
    }

    #[test]
    fn an_idle_flush_writes_nothing() {
        let mut b = Buffer::new();
        assert!(b.is_empty());
        assert!(b.take().is_none());
    }

    #[test]
    fn a_flush_writes_every_line_once_and_empties_the_buffer() {
        let mut b = Buffer::new();
        b.push("one".to_owned());
        b.push("two".to_owned());
        assert_eq!(b.len(), 2);
        assert_eq!(b.take().unwrap(), "one\ntwo\n");
        assert!(b.is_empty(), "a flushed line would be written twice");
        assert!(b.take().is_none());
    }
}
