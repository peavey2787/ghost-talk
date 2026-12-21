//! Drives `address_transactions` against a scripted local REST server.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use super::{KaspaAddress, RestHistory};

const ADDRESS: &str = "kaspa:qqre4wt08dp0rvmxwqgwdkz4zu4m36g9uvmfledd27mx939uxe2yjpmmd37zq";

/// One scripted reply: status, optional `x-next-page-before`, JSON body.
type Reply = (u16, Option<&'static str>, &'static str);

/// Serves `replies` in order and returns the base URL plus the request lines.
fn serve(replies: Vec<Reply>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    std::thread::spawn(move || {
        for (reply, stream) in replies.into_iter().zip(listener.incoming()) {
            let mut stream = stream.expect("accept");
            let mut lines = BufReader::new(stream.try_clone().expect("clone")).lines();
            log.lock().unwrap().push(lines.next().unwrap().unwrap());
            while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
            let (status, cursor, body) = reply;
            let header = cursor.map_or(String::new(), |c| format!("x-next-page-before: {c}\r\n"));
            let response = format!(
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\n{header}content-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).expect("write");
        }
    });
    (base, seen)
}

async fn fetch(
    replies: Vec<Reply>,
    stop: Option<u64>,
) -> (Result<Vec<String>, String>, Vec<String>) {
    let (base, seen) = serve(replies);
    let address = KaspaAddress::parse(ADDRESS).expect("address");
    let result = RestHistory::new(&base, 8)
        .address_transactions(&address, stop)
        .await
        .map(|entries| entries.into_iter().map(|e| e.transaction_id).collect());
    let requests = seen.lock().unwrap().clone();
    (result, requests)
}

#[tokio::test]
async fn pages_follow_the_cursor_until_an_empty_page() {
    let (result, requests) = fetch(
        vec![
            (
                200,
                Some("500"),
                r#"[{"transaction_id":"a","block_time":900}]"#,
            ),
            (200, None, r#"[{"transaction_id":"b","block_time":400}]"#),
        ],
        None,
    )
    .await;
    assert_eq!(result.unwrap(), ["a", "b"]);
    assert!(requests[1].contains("before=500"));
}

#[tokio::test]
async fn paging_stops_at_the_catch_up_time() {
    let (result, requests) = fetch(
        vec![(
            200,
            Some("500"),
            r#"[{"transaction_id":"a","block_time":400}]"#,
        )],
        Some(600),
    )
    .await;
    assert_eq!(result.unwrap(), ["a"]);
    assert_eq!(requests.len(), 1);
}

#[tokio::test]
async fn empty_pages_end_and_stuck_cursors_or_errors_fail() {
    let (empty, _) = fetch(vec![(200, Some("5"), "[]")], None).await;
    assert!(empty.unwrap().is_empty());
    let page = r#"[{"transaction_id":"a"}]"#;
    let (stuck, _) = fetch(vec![(200, Some("5"), page), (200, Some("5"), page)], None).await;
    assert!(stuck.unwrap_err().contains("did not advance"));
    let (failed, _) = fetch(vec![(503, None, "{}")], None).await;
    assert!(failed.is_err());
}
