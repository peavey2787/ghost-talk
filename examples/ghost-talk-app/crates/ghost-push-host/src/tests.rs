use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use ghost_history::{HistoryTx, RestHistory};

use crate::config::{HostConfig, WakeTarget};
use crate::watch::WatchState;
use crate::{poll_once, wake};

const ADDRESS: &str = "kaspa:qqre4wt08dp0rvmxwqgwdkz4zu4m36g9uvmfledd27mx939uxe2yjpmmd37zq";

fn tx(id: &str, payload: &[u8]) -> HistoryTx {
    HistoryTx {
        transaction_id: id.into(),
        accepting_block_blue_score: None,
        block_time: Some(1),
        payload: payload.to_vec(),
        addresses: Vec::new(),
    }
}

/// Answers every request with `body` and records each request's first line and body.
fn serve(status: u16, body: &'static str, count: usize) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    std::thread::spawn(move || {
        for stream in listener.incoming().take(count) {
            let mut stream = stream.expect("accept");
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut first = String::new();
            reader.read_line(&mut first).expect("line");
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).expect("header");
                if line.trim().is_empty() {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap_or(0);
                }
            }
            let mut payload = vec![0; length];
            std::io::Read::read_exact(&mut reader, &mut payload).expect("body");
            log.lock().unwrap().push(format!(
                "{}{}",
                first.trim(),
                String::from_utf8_lossy(&payload)
            ));
            let response = format!(
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).expect("write");
        }
    });
    (base, seen)
}

#[test]
fn config_requires_addresses_targets_https_and_a_sane_interval() {
    let ok = r#"{"addresses":["a"],"targets":[{"kind":"unified_push","endpoint":"https://up.example/x"}]}"#;
    let config = HostConfig::parse(ok).expect("valid");
    assert_eq!(
        (config.rest.as_str(), config.interval_secs),
        ("https://api.kaspa.org", 30)
    );
    for bad in [
        r#"{"addresses":[],"targets":[{"kind":"unified_push","endpoint":"https://u"}]}"#,
        r#"{"addresses":["a"],"targets":[{"kind":"unified_push","endpoint":"http://u"}]}"#,
        r#"{"addresses":["a"],"interval_secs":1,"targets":[{"kind":"unified_push","endpoint":"https://u"}]}"#,
        r#"{"addresses":["a"],"targets":[{"kind":"apns_relay","relay":"ftp://r","wake_token":"t"}]}"#,
        "not json",
    ] {
        assert!(HostConfig::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn only_new_ghost_carriers_count_and_polls_overlap() {
    let mut state = WatchState::starting_at(1_000);
    let batch = [
        tx("a", b"GHST1"),
        tx("b", b"plain spend"),
        tx("a", b"GHST1"),
    ];
    assert_eq!(state.absorb(&batch, 10_000_000), 1);
    assert_eq!(state.since_ms, 10_000_000 - 5 * 60 * 1000);
    assert_eq!(state.absorb(&batch, 10_000_500), 0);
    assert_eq!(state.since_ms, 10_000_500 - 5 * 60 * 1000);
    // A clock that steps backwards never moves the poll window back.
    assert_eq!(state.absorb(&[tx("c", b"KKTP:x")], 10), 1);
    assert_eq!(state.since_ms, 10_000_500 - 5 * 60 * 1000);
}

#[test]
fn wakes_carry_no_message_content() {
    let client = reqwest::Client::new();
    let up = WakeTarget::UnifiedPush {
        endpoint: "https://up.example/e".into(),
    };
    let request = wake::request(&client, &up).build().expect("request");
    assert_eq!(
        request.body().and_then(|b| b.as_bytes()),
        Some(wake::UNIFIED_PUSH_BODY.as_bytes())
    );
    assert_eq!(request.headers()["Urgency"], "high");
    let relay = WakeTarget::ApnsRelay {
        relay: "https://r.example/api/wake".into(),
        wake_token: "tok".into(),
    };
    let request = wake::request(&client, &relay).build().expect("request");
    assert_eq!(
        request.body().and_then(|b| b.as_bytes()),
        Some(br#"{"wakeToken":"tok"}"#.as_slice())
    );
}

fn config(rest: String, targets: Vec<WakeTarget>) -> HostConfig {
    HostConfig {
        rest,
        interval_secs: 30,
        addresses: vec![ADDRESS.into()],
        targets,
    }
}

#[tokio::test]
async fn new_mail_wakes_every_target_and_reports_failures() {
    let (archive, _) = serve(
        200,
        r#"[{"transaction_id":"t1","block_time":5,"payload":"4748535431"}]"#,
        1,
    );
    let (phone, woken) = serve(200, "{}", 1);
    let (broken, _) = serve(500, "{}", 1);
    let config = config(
        archive.clone(),
        vec![
            WakeTarget::UnifiedPush {
                endpoint: format!("{phone}/up"),
            },
            WakeTarget::ApnsRelay {
                relay: format!("{broken}/api/wake"),
                wake_token: "w".into(),
            },
        ],
    );
    let mut state = WatchState::starting_at(0);
    let line = poll_once(
        &RestHistory::new(&archive, 2),
        &reqwest::Client::new(),
        &config,
        &mut state,
    )
    .await;
    assert!(line.starts_with("1 new message(s)"), "{line}");
    assert!(line.contains("500"), "{line}");
    assert_eq!(
        woken.lock().unwrap().as_slice(),
        [format!("POST /up HTTP/1.1{}", wake::UNIFIED_PUSH_BODY)]
    );
}

#[tokio::test]
async fn quiet_or_failing_archives_wake_nobody() {
    let target = vec![WakeTarget::UnifiedPush {
        endpoint: "https://unused.invalid".into(),
    }];
    let client = reqwest::Client::new();
    let (quiet, _) = serve(200, "[]", 1);
    let mut state = WatchState::starting_at(0);
    let line = poll_once(
        &RestHistory::new(&quiet, 2),
        &client,
        &config(quiet.clone(), target.clone()),
        &mut state,
    )
    .await;
    assert!(line.is_empty());
    let (down, _) = serve(503, "{}", 1);
    let line = poll_once(
        &RestHistory::new(&down, 2),
        &client,
        &config(down.clone(), target),
        &mut state,
    )
    .await;
    assert!(line.starts_with("archive unreachable"), "{line}");
}
