use tbx_http::{Decision, Limits, Method, Reply, Table};
use tbx_parity::{Case, run};

async fn server(allow_history: bool) -> std::net::SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mut table = Table::new("deploy.tuxblox.net");
    if allow_history {
        table = table.get("/history", "history");
    }
    tokio::spawn(tbx_http::serve_with(
        listener,
        table,
        |d: Decision, _: Method| match d {
            Decision::Forbidden => Reply::forbidden_json(),
            Decision::Route(_) => Reply {
                status: 200,
                content_type: "text/plain; charset=utf-8",
                body: b"ok".to_vec(),
                cache_control: None,
                connection_close: true,
            },
        },
        Limits::default(),
    ));
    addr
}

fn corpus() -> Vec<Case> {
    [
        ("history", "GET /history HTTP/1.1"),
        ("unknown path", "GET /nope HTTP/1.1"),
        ("wrong method", "POST /history HTTP/1.1"),
        ("wrong host", "GET /history HTTP/1.1"),
    ]
    .iter()
    .map(|(name, line)| {
        let host = if *name == "wrong host" {
            "setup.tuxblox.net"
        } else {
            "deploy.tuxblox.net"
        };
        Case {
            name: (*name).to_owned(),
            request: format!("{line}\r\nHost: {host}\r\nConnection: close\r\n\r\n"),
        }
    })
    .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn two_identical_servers_report_parity() {
    let old = server(true).await;
    let new = server(true).await;
    let failures = tokio::task::spawn_blocking(move || run(old, new, &corpus()))
        .await
        .unwrap()
        .unwrap();
    assert!(failures.is_empty(), "{failures:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_route_missing_from_one_server_is_caught() {
    let old = server(true).await;
    let new = server(false).await;
    let failures = tokio::task::spawn_blocking(move || run(old, new, &corpus()))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_eq!(failures[0].0, "history");
}
