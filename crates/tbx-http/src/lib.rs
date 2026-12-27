#![allow(clippy::doc_markdown)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::missing_panics_doc)]

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Route(&'static str),
    Forbidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    /// HEAD is always accepted where GET is also accepted.
    Head,
    Post,
    Put,
}

impl Method {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Method> {
        match raw {
            "GET" => Some(Method::Get),
            "HEAD" => Some(Method::Head),
            "POST" => Some(Method::Post),
            "PUT" => Some(Method::Put),
            _ => None,
        }
    }

    /// HEAD routes as GET
    fn routes_as(self) -> Method {
        match self {
            Method::Head => Method::Get,
            other => other,
        }
    }
}

struct Allow {
    method: Method,
    path: &'static str,
    handler: &'static str,
}

pub struct Table {
    host: &'static str,
    allows: Vec<Allow>,
}

impl Table {
    #[must_use]
    pub fn new(host: &'static str) -> Self {
        Table {
            host,
            allows: Vec::new(),
        }
    }

    #[must_use]
    pub fn get(mut self, path: &'static str, handler: &'static str) -> Self {
        self.allows.push(Allow {
            method: Method::Get,
            path,
            handler,
        });
        self
    }

    #[must_use]
    pub fn post(mut self, path: &'static str, handler: &'static str) -> Self {
        self.allows.push(Allow {
            method: Method::Post,
            path,
            handler,
        });
        self
    }

    #[must_use]
    pub fn put(mut self, path: &'static str, handler: &'static str) -> Self {
        self.allows.push(Allow {
            method: Method::Put,
            path,
            handler,
        });
        self
    }

    #[must_use]
    pub fn decide(&self, method: &str, path: &str, host: &str) -> Decision {
        if normalise_host(host) != self.host {
            return Decision::Forbidden;
        }
        let Some(method) = Method::parse(method) else {
            return Decision::Forbidden;
        };
        let method = method.routes_as();
        let path = normalise_path(path);
        for allow in &self.allows {
            if allow.path == path && allow.method == method {
                return Decision::Route(allow.handler);
            }
        }
        Decision::Forbidden
    }
}

#[must_use]
pub fn normalise_host(raw: &str) -> String {
    raw.split(':').next().unwrap_or("").to_ascii_lowercase()
}

/// A trailing slash is the only normalisation
fn normalise_path(path: &str) -> &str {
    match path.strip_suffix('/') {
        // Never the root itself. root must stay "/"
        Some(stripped) if !stripped.is_empty() => stripped,
        _ => path,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
    pub cache_control: Option<&'static str>,
    pub connection_close: bool,
}

impl Reply {
    #[must_use]
    pub fn forbidden_json() -> Reply {
        Reply {
            status: 403,
            content_type: "application/json; charset=utf-8",
            body: br#"{"error":403,"message":"Forbidden"}"#.to_vec(),
            cache_control: None,
            connection_close: true,
        }
    }

    #[must_use]
    pub fn forbidden_setup(now_utc: &str) -> Reply {
        Reply {
            status: 403,
            content_type: "application/json; charset=utf-8",
            body: format!(r#"{{"success":false,"reason":"Forbidden","cacheUTC":"{now_utc}"}}"#)
                .into_bytes(),
            cache_control: None,
            connection_close: false,
        }
    }

    #[must_use]
    pub fn forbidden_text() -> Reply {
        Reply {
            status: 403,
            content_type: "text/plain; charset=utf-8",
            body: b"403 Forbidden".to_vec(),
            cache_control: None,
            connection_close: false,
        }
    }

    #[must_use]
    pub fn forbidden_static() -> Reply {
        Reply {
            status: 403,
            content_type: "text/plain",
            body: b"403 Forbidden".to_vec(),
            cache_control: None,
            connection_close: false,
        }
    }

    #[must_use]
    pub fn headers(&self) -> Vec<(&'static str, String)> {
        let mut h = vec![
            ("Content-Type", self.content_type.to_string()),
            ("Content-Length", self.body.len().to_string()),
        ];
        if let Some(cache) = self.cache_control {
            h.push(("Cache-Control", cache.to_string()));
        }
        if self.connection_close {
            h.push(("Connection", "close".to_string()));
        }
        h
    }

    #[must_use]
    pub fn body_for(&self, method: Method) -> &[u8] {
        match method {
            Method::Head => &[],
            _ => &self.body,
        }
    }
}

#[must_use]
pub fn into_response(reply: &Reply, method: Method) -> hyper::Response<bytes::Bytes> {
    let mut builder = hyper::Response::builder().status(reply.status);
    for (name, value) in reply.headers() {
        builder = builder.header(name, value);
    }
    builder
        .body(bytes::Bytes::copy_from_slice(reply.body_for(method)))
        .expect("reply headers are valid by construction")
}

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub header_read_timeout: std::time::Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            header_read_timeout: std::time::Duration::from_secs(60),
        }
    }
}

pub async fn serve<F>(listener: tokio::net::TcpListener, table: Table, answer: F)
where
    F: Fn(Decision, Method) -> Reply + Send + Sync + 'static,
{
    serve_with(listener, table, answer, Limits::default()).await;
}

pub async fn serve_with<F>(
    listener: tokio::net::TcpListener,
    table: Table,
    answer: F,
    limits: Limits,
) where
    F: Fn(Decision, Method) -> Reply + Send + Sync + 'static,
{
    serve_raw(
        listener,
        move |incoming: &Incoming<'_>| {
            let decision = table.decide(incoming.raw_method, incoming.path, incoming.host);
            answer(decision, incoming.method.unwrap_or(Method::Get))
        },
        limits,
    )
    .await;
}

/// A request, before any routing decision.
#[derive(Debug, Clone, Copy)]
pub struct Incoming<'a> {
    /// None for a method this server does not speak.
    pub method: Option<Method>,
    pub raw_method: &'a str,
    pub path: &'a str,
    pub query: &'a str,
    /// Already port-stripped and lowercased.
    pub host: &'a str,
    pub user_agent: &'a str,
    pub real_ip: Option<&'a str>,
}

/// Serves with no route table, for hosts whose reply is not an allowlist decision.
pub async fn serve_raw<F>(listener: tokio::net::TcpListener, handler: F, limits: Limits)
where
    F: Fn(&Incoming<'_>) -> Reply + Send + Sync + 'static,
{
    use std::sync::Arc;

    let handler = Arc::new(handler);

    loop {
        let (stream, _) = match listener.accept().await {
            Ok(pair) => pair,
            Err(e) if is_per_connection(&e) => continue,
            Err(_) => {
                // Retrying at once would spin a core.
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                continue;
            }
        };
        let handler = Arc::clone(&handler);

        tokio::spawn(async move {
            let io = hyper_util::rt::TokioIo::new(stream);
            let service =
                hyper::service::service_fn(move |req: hyper::Request<hyper::body::Incoming>| {
                    let handler = Arc::clone(&handler);
                    async move {
                        let raw_method = req.method().as_str().to_owned();
                        let header = |name| {
                            req.headers()
                                .get(name)
                                .and_then(|v| v.to_str().ok())
                                .unwrap_or_default()
                                .to_owned()
                        };
                        let host = normalise_host(&header(hyper::header::HOST));
                        let user_agent = header(hyper::header::USER_AGENT);
                        let real_ip = req
                            .headers()
                            .get("x-real-ip")
                            .and_then(|v| v.to_str().ok())
                            .map(ToOwned::to_owned);
                        let path = req.uri().path().to_owned();
                        let query = req.uri().query().unwrap_or_default().to_owned();
                        let method = Method::parse(&raw_method);
                        // Only HEAD withholds a body.
                        let body_rule = method.unwrap_or(Method::Get);

                        let reply = handler(&Incoming {
                            method,
                            raw_method: &raw_method,
                            path: &path,
                            query: &query,
                            host: &host,
                            user_agent: &user_agent,
                            real_ip: real_ip.as_deref(),
                        });
                        Ok::<_, std::convert::Infallible>(
                            into_response(&reply, body_rule).map(http_body_util::Full::new),
                        )
                    }
                });
            let mut builder = hyper::server::conn::http1::Builder::new();
            builder
                .timer(hyper_util::rt::TokioTimer::new())
                .header_read_timeout(limits.header_read_timeout);
            let _ = builder.serve_connection(io, service).await;
        });
    }
}

/// True when the listener itself is still healthy.
fn is_per_connection(e: &std::io::Error) -> bool {
    use std::io::ErrorKind::{ConnectionAborted, ConnectionRefused, ConnectionReset, Interrupted};
    matches!(
        e.kind(),
        ConnectionAborted | ConnectionReset | ConnectionRefused | Interrupted
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deploy_table() -> Table {
        Table::new("deploy.tuxblox.net")
            .get("/history", "history")
            .get("/v3/health", "health")
            .post("/v3/deploy-version", "deploy_version")
            .post("/v3/deploy-event", "deploy_event")
    }

    #[test]
    fn an_allowed_request_routes() {
        let t = deploy_table();
        assert_eq!(
            t.decide("GET", "/history", "deploy.tuxblox.net"),
            Decision::Route("history")
        );
        assert_eq!(
            t.decide("POST", "/v3/deploy-event", "deploy.tuxblox.net"),
            Decision::Route("deploy_event")
        );
    }

    #[test]
    fn head_is_accepted_wherever_get_is() {
        let t = deploy_table();
        assert_eq!(
            t.decide("HEAD", "/history", "deploy.tuxblox.net"),
            Decision::Route("history")
        );
    }

    #[test]
    fn a_trailing_slash_is_the_only_normalisation() {
        let t = deploy_table();
        assert_eq!(
            t.decide("GET", "/history/", "deploy.tuxblox.net"),
            Decision::Route("history")
        );
        assert_eq!(
            t.decide("GET", "//history", "deploy.tuxblox.net"),
            Decision::Forbidden
        );
    }

    #[test]
    fn an_unknown_path_is_refused() {
        let t = deploy_table();
        assert_eq!(
            t.decide("GET", "/nope", "deploy.tuxblox.net"),
            Decision::Forbidden
        );
    }

    #[test]
    fn a_child_of_a_real_path_is_refused() {
        let t = deploy_table();
        assert_eq!(
            t.decide("GET", "/history/2026", "deploy.tuxblox.net"),
            Decision::Forbidden
        );
        assert_eq!(
            t.decide("GET", "/v3/health/live", "deploy.tuxblox.net"),
            Decision::Forbidden
        );
    }

    #[test]
    fn a_real_path_with_the_wrong_method_is_refused_not_a_405() {
        let t = deploy_table();
        // axum answers 405 here and attaches Allow. Both say the path exists.
        assert_eq!(
            t.decide("POST", "/history", "deploy.tuxblox.net"),
            Decision::Forbidden
        );
        assert_eq!(
            t.decide("GET", "/v3/deploy-version", "deploy.tuxblox.net"),
            Decision::Forbidden
        );
    }

    #[test]
    fn a_host_that_is_not_this_service_is_refused() {
        let t = deploy_table();
        assert_eq!(
            t.decide("GET", "/history", "setup.tuxblox.net"),
            Decision::Forbidden
        );
        assert_eq!(
            t.decide("GET", "/history", "example.com"),
            Decision::Forbidden
        );
    }

    #[test]
    fn a_method_this_host_does_not_speak_is_refused() {
        let t = deploy_table();
        assert_eq!(
            t.decide("DELETE", "/history", "deploy.tuxblox.net"),
            Decision::Forbidden
        );
    }

    #[test]
    fn a_port_suffix_is_not_a_different_host() {
        let t = deploy_table();
        assert_eq!(
            t.decide("GET", "/history", "deploy.tuxblox.net:443"),
            Decision::Route("history")
        );
    }

    #[test]
    fn host_matching_ignores_case() {
        let t = deploy_table();
        assert_eq!(
            t.decide("GET", "/history", "DEPLOY.TuxBlox.NET"),
            Decision::Route("history")
        );
    }

    #[test]
    fn a_missing_host_is_refused() {
        let t = deploy_table();
        assert_eq!(t.decide("GET", "/history", ""), Decision::Forbidden);
    }

    #[test]
    fn each_host_refuses_in_its_own_shape() {
        assert_eq!(
            Reply::forbidden_json().body,
            br#"{"error":403,"message":"Forbidden"}"#.to_vec()
        );
        assert_eq!(
            Reply::forbidden_json().content_type,
            "application/json; charset=utf-8"
        );
        assert_eq!(
            Reply::forbidden_text().content_type,
            "text/plain; charset=utf-8"
        );
        assert_eq!(Reply::forbidden_static().content_type, "text/plain");
        assert_eq!(Reply::forbidden_static().body, b"403 Forbidden".to_vec());
    }

    #[test]
    fn every_refusal_is_a_403() {
        for r in [
            Reply::forbidden_json(),
            Reply::forbidden_text(),
            Reply::forbidden_static(),
            Reply::forbidden_setup("2000-01-01T00:00:00.000Z"),
        ] {
            assert_eq!(r.status, 403);
        }
    }

    #[test]
    fn the_setup_refusal_carries_its_timestamp() {
        let r = Reply::forbidden_setup("2000-01-01T00:00:00.000Z");
        assert_eq!(
            r.body,
            br#"{"success":false,"reason":"Forbidden","cacheUTC":"2000-01-01T00:00:00.000Z"}"#
                .to_vec()
        );
    }

    #[test]
    fn no_reply_can_carry_an_allow_header() {
        for r in [
            Reply::forbidden_json(),
            Reply::forbidden_text(),
            Reply::forbidden_static(),
            Reply::forbidden_setup("2000-01-01T00:00:00.000Z"),
        ] {
            for (name, _) in r.headers() {
                assert!(
                    !name.eq_ignore_ascii_case("allow"),
                    "a refusal carrying Allow says the path exists"
                );
            }
        }
    }

    #[test]
    fn a_refusal_closes_the_connection() {
        let r = Reply::forbidden_json();
        assert!(
            r.headers()
                .iter()
                .any(|(n, v)| *n == "Connection" && v == "close")
        );
    }

    #[test]
    fn the_setup_refusal_keeps_the_connection_open() {
        // deploy closes, setup does not. Making these uniform would be a contract change.
        let r = Reply::forbidden_setup("2000-01-01T00:00:00.000Z");
        assert!(!r.headers().iter().any(|(n, _)| *n == "Connection"));
    }

    #[test]
    fn content_length_is_the_body_length() {
        let r = Reply::forbidden_json();
        assert!(
            r.headers()
                .iter()
                .any(|(n, v)| *n == "Content-Length" && v == "35")
        );
    }

    #[test]
    fn head_gets_the_headers_and_no_body() {
        let r = Reply::forbidden_setup("2000-01-01T00:00:00.000Z");
        assert_eq!(r.body_for(Method::Get), r.body.as_slice());
        assert_eq!(r.body_for(Method::Head), b"");
        // Content-Length is still the body's length, not zero.
        assert!(
            r.headers()
                .iter()
                .any(|(n, v)| *n == "Content-Length" && v == "76")
        );
    }

    #[test]
    fn the_response_carries_the_status_and_headers() {
        let res = into_response(&Reply::forbidden_json(), Method::Get);
        assert_eq!(res.status().as_u16(), 403);
        assert_eq!(
            res.headers()["content-type"],
            "application/json; charset=utf-8"
        );
        assert_eq!(res.headers()["content-length"], "35");
        assert_eq!(res.headers()["connection"], "close");
        assert_eq!(
            res.body().as_ref(),
            br#"{"error":403,"message":"Forbidden"}"#
        );
    }

    #[test]
    fn a_response_never_carries_an_allow_header() {
        for r in [
            Reply::forbidden_json(),
            Reply::forbidden_text(),
            Reply::forbidden_static(),
            Reply::forbidden_setup("2000-01-01T00:00:00.000Z"),
        ] {
            for m in [Method::Get, Method::Head] {
                assert!(into_response(&r, m).headers().get("allow").is_none());
            }
        }
    }

    #[test]
    fn a_head_response_keeps_the_headers_and_drops_the_body() {
        let r = Reply::forbidden_setup("2000-01-01T00:00:00.000Z");
        let res = into_response(&r, Method::Head);
        assert_eq!(res.headers()["content-length"], "76");
        assert!(res.body().is_empty());
    }

    #[test]
    fn a_reply_without_a_cache_policy_sets_no_cache_header() {
        let res = into_response(&Reply::forbidden_text(), Method::Get);
        assert!(res.headers().get("cache-control").is_none());
    }

    async fn serving(table: Table) -> std::net::SocketAddr {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(serve(listener, table, |d, _| match d {
            Decision::Forbidden => Reply::forbidden_json(),
            Decision::Route(_) => Reply {
                status: 200,
                content_type: "text/plain; charset=utf-8",
                body: b"ok".to_vec(),
                cache_control: None,
                connection_close: false,
            },
        }));
        addr
    }

    async fn raw(addr: std::net::SocketAddr, request: &str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
        s.write_all(request.as_bytes()).await.unwrap();
        let mut buf = Vec::new();
        s.read_to_end(&mut buf).await.unwrap();
        String::from_utf8_lossy(&buf).into_owned()
    }

    #[tokio::test]
    async fn a_raw_host_can_answer_a_405_that_the_table_cannot() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(serve_raw(
            listener,
            |r: &Incoming<'_>| {
                if r.host != "geo.tuxblox.net" {
                    return Reply::forbidden_text();
                }
                if !matches!(r.method, Some(Method::Get | Method::Head)) {
                    return Reply {
                        status: 405,
                        content_type: "text/plain; charset=utf-8",
                        body: b"405 Method Not Allowed".to_vec(),
                        cache_control: None,
                        connection_close: false,
                    };
                }
                Reply {
                    status: 200,
                    content_type: "application/json; charset=utf-8",
                    body: format!("{{\"path\":\"{}\"}}", r.path).into_bytes(),
                    cache_control: Some("public, max-age=86400"),
                    connection_close: false,
                }
            },
            Limits::default(),
        ));

        let res = raw(
            addr,
            "DELETE /1.1.1.1 HTTP/1.1\r\nHost: geo.tuxblox.net\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert!(res.starts_with("HTTP/1.1 405"), "got: {res}");

        let res = raw(
            addr,
            "GET /1.1.1.1 HTTP/1.1\r\nHost: geo.tuxblox.net\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert!(
            res.contains("cache-control: public, max-age=86400"),
            "got: {res}"
        );
        assert!(res.ends_with(r#"{"path":"/1.1.1.1"}"#), "got: {res}");

        let res = raw(
            addr,
            "GET /1.1.1.1 HTTP/1.1\r\nHost: elsewhere.invalid\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert!(res.starts_with("HTTP/1.1 403"), "got: {res}");
    }

    #[tokio::test]
    async fn an_unknown_path_is_refused_over_a_real_socket() {
        let addr = serving(Table::new("deploy.tuxblox.net").get("/history", "history")).await;
        let res = raw(
            addr,
            "GET /nope HTTP/1.1\r\nHost: deploy.tuxblox.net\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert!(res.starts_with("HTTP/1.1 403 Forbidden"), "got: {res}");
        assert!(
            res.contains(r#"{"error":403,"message":"Forbidden"}"#),
            "got: {res}"
        );
    }

    #[tokio::test]
    async fn a_wrong_method_is_refused_without_an_allow_header() {
        let addr = serving(Table::new("deploy.tuxblox.net").get("/history", "history")).await;
        let res = raw(addr, "POST /history HTTP/1.1\r\nHost: deploy.tuxblox.net\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        assert!(res.starts_with("HTTP/1.1 403 Forbidden"), "got: {res}");
        assert!(!res.to_lowercase().contains("allow:"), "got: {res}");
    }

    #[tokio::test]
    async fn an_allowed_request_is_answered() {
        let addr = serving(Table::new("deploy.tuxblox.net").get("/history", "history")).await;
        let res = raw(
            addr,
            "GET /history HTTP/1.1\r\nHost: deploy.tuxblox.net\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert!(res.starts_with("HTTP/1.1 200 OK"), "got: {res}");
        assert!(res.ends_with("ok"), "got: {res}");
    }

    #[tokio::test]
    async fn a_head_request_gets_the_headers_and_no_body() {
        let addr = serving(Table::new("deploy.tuxblox.net").get("/history", "history")).await;
        let res = raw(
            addr,
            "HEAD /history HTTP/1.1\r\nHost: deploy.tuxblox.net\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert!(res.starts_with("HTTP/1.1 200 OK"), "got: {res}");
        assert!(res.contains("content-length: 2"), "got: {res}");
        assert!(!res.ends_with("ok"), "body was sent for HEAD: {res}");
    }
    #[tokio::test]
    async fn hyper_answers_malformed_requests_itself() {
        let addr = serving(Table::new("deploy.tuxblox.net").get("/history", "history")).await;
        let res = raw(
            addr,
            "GET /history HTTP/9.9\r\nHost: deploy.tuxblox.net\r\n\r\n",
        )
        .await;
        assert!(res.starts_with("HTTP/1.1 400"), "got: {res}");
    }

    #[tokio::test]
    async fn a_connection_that_sends_nothing_is_dropped() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let limits = Limits {
            header_read_timeout: std::time::Duration::from_millis(150),
        };
        tokio::spawn(serve_with(
            listener,
            Table::new("deploy.tuxblox.net").get("/history", "history"),
            |_, _| Reply::forbidden_json(),
            limits,
        ));
        let res = raw(addr, "").await;
        assert!(
            res.is_empty() || res.starts_with("HTTP/1.1 4"),
            "got: {res}"
        );
    }
}
