//! P3-10 `updates`. `$SRC` `updater.ts` has no unit file; the pure rules (channel, weekly cadence, error text) are
//! already tested in `libs/desktop-model`. These tests are written from the spec against a local HTTP feed: feed parse,
//! status machine, channel file, weekly rule, error text without the feed URL, download page only when available.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::sync::{Arc, Mutex};

use gx_contracts::Origin;
use gx_desktop_model::updates::UpdateStatus;
use gx_feature_updates::{UpdateConfig, UpdatesFeature, UpdatesState};
use gx_kernel::CommandError;
use gx_platform::{HttpClient, OsIntegration, Unsupported, UreqHttpClient};
use gx_test_support::TestKernel;
use serde_json::{json, Value};

/// Serves `(status, body)` for every request and records the request paths.
struct Feed {
    port: u16,
    paths: Arc<Mutex<Vec<String>>>,
}

fn serve(status: u16, body: &'static str) -> Feed {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let paths = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&paths);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            seen.lock()
                .unwrap()
                .push(line.split_whitespace().nth(1).unwrap_or("").to_owned());
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                if h.trim().is_empty() {
                    break;
                }
            }
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    Feed { port, paths }
}

#[derive(Default)]
struct FakeOs {
    opened: Mutex<Vec<String>>,
}

impl OsIntegration for FakeOs {
    fn add_recent_document(&self, _p: &std::path::Path) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
    fn clear_recent_documents(&self) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
    fn set_dock_badge(&self, _t: &str) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
    fn bounce_dock(&self) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
    fn open_in_terminal(&self, _a: &str, _d: &std::path::Path) -> Result<bool, Unsupported> {
        Err(Unsupported)
    }
    fn reveal_in_file_manager(&self, _p: &std::path::Path) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
    fn open_external(&self, url: &str) -> Result<(), Unsupported> {
        self.opened.lock().unwrap().push(url.to_owned());
        Ok(())
    }
}

fn kernel(feed: Option<String>) -> (TestKernel, Arc<FakeOs>) {
    let os = Arc::new(FakeOs::default());
    let config = feed.map(|feed| UpdateConfig {
        feed,
        current_version: "1.2.0".into(),
        download_page: "https://example.com/download".into(),
    });
    let k = TestKernel::builder()
        .feature(UpdatesFeature::new(config))
        .service(Arc::new(UreqHttpClient) as Arc<dyn HttpClient>)
        .service(Arc::clone(&os) as Arc<dyn OsIntegration>)
        .build()
        .unwrap();
    (k, os)
}

fn status(k: &TestKernel) -> UpdateStatus {
    k.kernel.view().slice::<UpdatesState>().unwrap().status().clone()
}

fn check(k: &mut TestKernel, params: Value) {
    k.run("updates.check", params).unwrap();
    assert!(k.settle());
}

#[test]
fn a_newer_feed_version_is_available_with_its_notes() {
    let feed = serve(200, "version: 1.3.0\nreleaseNotes: |\n  Faster\n  Safer\n");
    let (mut k, _os) = kernel(Some(format!("http://127.0.0.1:{}/feed/", feed.port)));
    assert_eq!(status(&k), UpdateStatus::Idle);
    check(&mut k, json!({ "now": 1000 }));
    assert_eq!(
        status(&k),
        UpdateStatus::Available {
            version: "1.3.0".into(),
            notes: Some("Faster\nSafer".into())
        }
    );
    assert_eq!(feed.paths.lock().unwrap()[0], "/feed/latest.yml");
    assert_eq!(
        k.kernel.view().slice::<UpdatesState>().unwrap().last_checked_at(),
        Some(1000)
    );
}

#[test]
fn the_running_version_is_up_to_date_and_rc_users_read_the_rc_file() {
    let feed = serve(200, "version: 1.2.0\n");
    let (mut k, _os) = kernel(Some(format!("http://127.0.0.1:{}", feed.port)));
    check(&mut k, json!({ "now": 1, "allowReleaseCandidates": true }));
    assert_eq!(
        status(&k),
        UpdateStatus::UpToDate {
            current: "1.2.0".into()
        }
    );
    assert_eq!(feed.paths.lock().unwrap()[0], "/rc.yml");
}

#[test]
fn a_failing_feed_gives_an_error_that_never_shows_the_feed_address() {
    for (code, body) in [(500, "boom"), (200, "<html>not a feed</html>"), (404, "nope")] {
        let feed = serve(code, body);
        let (mut k, _os) = kernel(Some(format!("http://127.0.0.1:{}/secret-token-path", feed.port)));
        check(&mut k, json!({ "now": 1 }));
        let UpdateStatus::Error { message } = status(&k) else {
            panic!("{:?}", status(&k))
        };
        assert!(
            !message.contains("secret-token-path") && !message.contains("127.0.0.1"),
            "{message}"
        );
        assert!(!message.is_empty());
    }
    // Nothing listens at all.
    let (mut k, _os) = kernel(Some("http://127.0.0.1:1/secret-token-path".into()));
    check(&mut k, json!({ "now": 1 }));
    let UpdateStatus::Error { message } = status(&k) else {
        panic!()
    };
    assert!(
        !message.contains("secret-token-path") && !message.contains("127.0.0.1"),
        "{message}"
    );
}

#[test]
fn a_build_without_a_usable_feed_is_unavailable_and_never_reads_anything() {
    for feed in [
        None,
        Some("file:///etc/passwd".to_owned()),
        Some("ftp://x".to_owned()),
    ] {
        let (mut k, _os) = kernel(feed);
        assert!(matches!(status(&k), UpdateStatus::Unavailable { .. }));
        check(&mut k, json!({ "now": 1 }));
        assert!(matches!(status(&k), UpdateStatus::Unavailable { .. }));
        assert!(!k
            .run("updates.checkIfDue", json!({ "enabled": true, "now": 1 }))
            .unwrap()
            .as_bool()
            .unwrap());
    }
}

#[test]
fn the_weekly_check_runs_only_when_enabled_and_due() {
    const WEEK: i64 = 7 * 24 * 60 * 60 * 1000;
    let feed = serve(200, "version: 1.2.0\n");
    let (mut k, _os) = kernel(Some(format!("http://127.0.0.1:{}", feed.port)));
    let due =
        |k: &mut TestKernel, params: Value| k.run("updates.checkIfDue", params).unwrap().as_bool().unwrap();
    assert!(!due(&mut k, json!({ "enabled": false, "now": 10 * WEEK })));
    assert!(!due(
        &mut k,
        json!({ "enabled": true, "now": 10 * WEEK, "lastCheckedAt": 10 * WEEK - 1000 })
    ));
    assert!(feed.paths.lock().unwrap().is_empty());
    assert!(due(
        &mut k,
        json!({ "enabled": true, "now": 10 * WEEK, "lastCheckedAt": 2 * WEEK })
    ));
    assert!(k.settle());
    assert_eq!(feed.paths.lock().unwrap().len(), 1);
    // That check was remembered: asking again right away is not due.
    assert!(!due(&mut k, json!({ "enabled": true, "now": 10 * WEEK + 5 })));
}

#[test]
fn the_download_page_opens_only_for_an_available_update_and_only_for_the_ui_side() {
    let feed = serve(200, "version: 9.9.9\n");
    let (mut k, os) = kernel(Some(format!("http://127.0.0.1:{}", feed.port)));
    k.run("updates.openDownloadPage", json!(null)).unwrap();
    assert!(os.opened.lock().unwrap().is_empty(), "nothing available yet");
    check(&mut k, json!({ "now": 1 }));
    k.run("updates.openDownloadPage", json!(null)).unwrap();
    assert_eq!(*os.opened.lock().unwrap(), ["https://example.com/download"]);
    // Only a job may report a check result.
    for origin in [Origin::Ui, Origin::Control, Origin::Askpass] {
        let err = k
            .run_as(
                origin,
                "updates.checked",
                json!({ "now": 1, "ok": true, "feed": { "version": "0.0.1" } }),
            )
            .unwrap_err();
        assert_eq!(err, CommandError::Forbidden, "{origin:?}");
    }
}

#[test]
fn an_error_text_that_carries_the_feed_address_is_cleaned_before_it_is_kept() {
    let (mut k, _os) = kernel(Some("http://127.0.0.1:1".into()));
    k.run_as(
        Origin::Job,
        "updates.checked",
        json!({ "now": 1, "ok": false, "error": "request failed: GET https://updates.example.com/feed/latest.yml?token=SECRET failed" }),
    )
    .unwrap();
    let UpdateStatus::Error { message } = status(&k) else {
        panic!()
    };
    assert!(
        !message.contains("SECRET") && !message.contains("updates.example.com"),
        "{message}"
    );
    assert!(message.contains("the update server"), "{message}");
}
