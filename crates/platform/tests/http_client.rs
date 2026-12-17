//! P2-10 HTTP client: `$SRC` has only the interface, so these tests come from the plan: size cap and timeout against a
//! local server, plus `fetch`-like semantics (a non-2xx status is an answer).
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gx_contracts::CancelToken;
use gx_platform::{HttpClient, HttpError, HttpLimits, HttpMethod, HttpRequest, UreqHttpClient};

/// What the server saw.
#[derive(Debug, Clone, Default)]
struct Seen {
    request_line: String,
    headers: Vec<String>,
    body: Vec<u8>,
}

/// Serves ONE connection: reads the request, records it, then runs `respond`. Returns the base URL and the record.
fn serve_once(respond: impl FnOnce(&mut TcpStream) + Send + 'static) -> (String, Arc<Mutex<Seen>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let seen = Arc::new(Mutex::new(Seen::default()));
    let record = Arc::clone(&seen);
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        // Read the head byte by byte until the blank line.
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            if stream.read(&mut byte).unwrap_or(0) == 0 {
                return;
            }
            head.push(byte[0]);
        }
        let text = String::from_utf8_lossy(&head).into_owned();
        let mut lines = text.split("\r\n").filter(|l| !l.is_empty());
        let request_line = lines.next().unwrap_or_default().to_owned();
        let headers: Vec<String> = lines.map(str::to_owned).collect();
        let length = headers
            .iter()
            .find_map(|h| {
                h.to_ascii_lowercase()
                    .strip_prefix("content-length:")
                    .map(|v| v.trim().parse::<usize>().unwrap_or(0))
            })
            .unwrap_or(0);
        let mut body = vec![0u8; length];
        stream.read_exact(&mut body).unwrap();
        *record.lock().unwrap() = Seen {
            request_line,
            headers,
            body,
        };
        respond(&mut stream);
    });
    (url, seen)
}

fn ok_response(stream: &mut TcpStream, status: &str, extra: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(body).unwrap();
}

fn send(request: &HttpRequest, limits: &HttpLimits) -> Result<gx_platform::HttpResponse, HttpError> {
    UreqHttpClient.request(request, limits, &CancelToken::new())
}

#[test]
fn http_get_returns_status_headers_and_body() {
    let (url, seen) = serve_once(|s| ok_response(s, "200 OK", "X-Thing: yes\r\n", b"hello"));
    let response = send(
        &HttpRequest::get(format!("{url}/path?q=1")),
        &HttpLimits::default(),
    )
    .unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(response.body, b"hello");
    assert!(
        response.headers.iter().any(|(k, v)| k == "x-thing" && v == "yes"),
        "{:?}",
        response.headers
    );
    assert_eq!(seen.lock().unwrap().request_line, "GET /path?q=1 HTTP/1.1");
}

#[test]
fn http_a_non_2xx_status_is_an_answer_not_an_error() {
    let (url, _) = serve_once(|s| ok_response(s, "404 Not Found", "", b"nope"));
    let response = send(&HttpRequest::get(url), &HttpLimits::default()).unwrap();
    assert_eq!(response.status, 404);
    assert_eq!(response.body, b"nope");
    let (url, _) = serve_once(|s| ok_response(s, "500 Internal Server Error", "", b""));
    assert_eq!(
        send(&HttpRequest::get(url), &HttpLimits::default())
            .unwrap()
            .status,
        500
    );
}

#[test]
fn http_post_sends_method_headers_and_body() {
    let (url, seen) = serve_once(|s| ok_response(s, "201 Created", "", b"{}"));
    let request = HttpRequest {
        method: HttpMethod::Post,
        url: format!("{url}/items"),
        headers: vec![
            ("X-Token".into(), "abc".into()),
            ("Content-Type".into(), "application/json".into()),
        ],
        body: br#"{"a":1}"#.to_vec(),
    };
    assert_eq!(send(&request, &HttpLimits::default()).unwrap().status, 201);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.request_line, "POST /items HTTP/1.1");
    assert!(
        seen.headers
            .iter()
            .any(|h| h.eq_ignore_ascii_case("x-token: abc")),
        "{:?}",
        seen.headers
    );
    assert!(seen
        .headers
        .iter()
        .any(|h| h.eq_ignore_ascii_case("content-type: application/json")));
    assert_eq!(seen.body, br#"{"a":1}"#);
}

#[test]
fn http_every_method_is_sent_as_itself() {
    for (method, name) in [
        (HttpMethod::Get, "GET"),
        (HttpMethod::Post, "POST"),
        (HttpMethod::Put, "PUT"),
        (HttpMethod::Patch, "PATCH"),
        (HttpMethod::Delete, "DELETE"),
    ] {
        let (url, seen) = serve_once(|s| ok_response(s, "200 OK", "", b""));
        let request = HttpRequest {
            method,
            url,
            headers: Vec::new(),
            body: Vec::new(),
        };
        send(&request, &HttpLimits::default()).unwrap();
        assert!(
            seen.lock().unwrap().request_line.starts_with(&format!("{name} ")),
            "{name}"
        );
    }
}

#[test]
fn http_a_body_exactly_at_the_cap_is_accepted_and_one_byte_more_is_refused() {
    let limits = HttpLimits {
        max_body_bytes: 1000,
        ..HttpLimits::default()
    };
    let (url, _) = serve_once(|s| ok_response(s, "200 OK", "", &[b'x'; 1000]));
    assert_eq!(send(&HttpRequest::get(url), &limits).unwrap().body.len(), 1000);
    let (url, _) = serve_once(|s| ok_response(s, "200 OK", "", &[b'x'; 1001]));
    assert_eq!(
        send(&HttpRequest::get(url), &limits),
        Err(HttpError::TooLarge(1000))
    );
}

#[test]
fn http_a_body_without_a_content_length_is_capped_too() {
    // The server streams more than the cap and closes; the client must stop at the cap instead of buffering it all.
    let limits = HttpLimits {
        max_body_bytes: 2048,
        ..HttpLimits::default()
    };
    let (url, _) = serve_once(|s| {
        s.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n")
            .unwrap();
        for _ in 0..64 {
            if s.write_all(&[b'y'; 1024]).is_err() {
                return;
            }
        }
    });
    assert_eq!(
        send(&HttpRequest::get(url), &limits),
        Err(HttpError::TooLarge(2048))
    );
}

#[test]
fn http_a_server_that_never_answers_times_out_within_the_limit() {
    let (url, _) = serve_once(|_stream| std::thread::sleep(Duration::from_secs(3)));
    let limits = HttpLimits {
        timeout: Duration::from_millis(300),
        ..HttpLimits::default()
    };
    let started = Instant::now();
    assert_eq!(send(&HttpRequest::get(url), &limits), Err(HttpError::Timeout));
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "took {:?}",
        started.elapsed()
    );
}

#[test]
fn http_a_server_that_stalls_in_the_middle_of_the_body_times_out() {
    let (url, _) = serve_once(|s| {
        s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\npartial")
            .unwrap();
        std::thread::sleep(Duration::from_secs(3));
    });
    let limits = HttpLimits {
        timeout: Duration::from_millis(300),
        ..HttpLimits::default()
    };
    let started = Instant::now();
    assert!(matches!(
        send(&HttpRequest::get(url), &limits),
        Err(HttpError::Timeout | HttpError::Failed(_))
    ));
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "took {:?}",
        started.elapsed()
    );
}

#[test]
fn http_only_absolute_http_and_https_urls_are_accepted() {
    for url in [
        "",
        "example.com",
        "file:///etc/passwd",
        "ftp://example.com/x",
        "/relative",
        "javascript:alert(1)",
    ] {
        assert_eq!(
            send(&HttpRequest::get(url), &HttpLimits::default()),
            Err(HttpError::InvalidUrl(url.to_owned())),
            "{url:?}"
        );
    }
}

#[test]
fn http_a_cancelled_token_stops_the_request_before_it_connects() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let token = CancelToken::new();
    token.cancel();
    assert_eq!(
        UreqHttpClient.request(&HttpRequest::get(url), &HttpLimits::default(), &token),
        Err(HttpError::Cancelled)
    );
    assert!(listener.accept().is_err(), "a cancelled request must not connect");
}

#[test]
fn http_a_refused_connection_is_a_failure() {
    // Bind to learn a free port, then close it.
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let result = send(
        &HttpRequest::get(format!("http://127.0.0.1:{port}/")),
        &HttpLimits::default(),
    );
    assert!(matches!(result, Err(HttpError::Failed(_))), "{result:?}");
}

#[test]
fn http_follows_a_redirect() {
    let (target, _) = serve_once(|s| ok_response(s, "200 OK", "", b"final"));
    let location = format!("Location: {target}/moved\r\n");
    let (url, _) = serve_once(move |s| ok_response(s, "302 Found", &location, b""));
    let response = send(&HttpRequest::get(url), &HttpLimits::default()).unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(response.body, b"final");
}

#[test]
fn http_default_limits_are_a_cap_of_ten_megabytes_and_fifteen_seconds() {
    let limits = HttpLimits::default();
    assert_eq!(limits.max_body_bytes, 10 * 1024 * 1024);
    assert_eq!(limits.timeout, Duration::from_secs(15));
}

#[test]
fn http_a_token_cancelled_while_waiting_drops_the_answer() {
    let (url, _) = serve_once(|s| {
        std::thread::sleep(Duration::from_millis(400));
        ok_response(s, "200 OK", "", b"late");
    });
    let token = CancelToken::new();
    let canceller = token.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        canceller.cancel();
    });
    assert_eq!(
        UreqHttpClient.request(&HttpRequest::get(url), &HttpLimits::default(), &token),
        Err(HttpError::Cancelled)
    );
}
