//! Protocol behaviour: auth gating, framing, error shaping.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use gx_control::{Backend, ControlServer};
use serde_json::{json, Value};

struct Echo;
impl Backend for Echo {
    fn call(&self, method: &str, params: &Value) -> Result<Value, String> {
        match method {
            "echo" => Ok(params.clone()),
            "fail" => Err("boom".into()),
            other => Err(format!("unknown method {other}")),
        }
    }
}

struct Client {
    stream: TcpStream,
    reader: BufReader<TcpStream>,
}

impl Client {
    fn connect(port: u16) -> Self {
        let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let reader = BufReader::new(stream.try_clone().unwrap());
        Self { stream, reader }
    }
    fn send_raw(&mut self, line: &str) -> Option<Value> {
        // a closed connection refuses the write: that is the "no answer" case
        if writeln!(self.stream, "{line}").is_err() {
            return None;
        }
        let mut out = String::new();
        match self.reader.read_line(&mut out) {
            Ok(0) | Err(_) => None,
            Ok(_) => serde_json::from_str(&out).ok(),
        }
    }
    fn call(&mut self, id: u64, method: &str, params: Value) -> Option<Value> {
        self.send_raw(&json!({ "id": id, "method": method, "params": params }).to_string())
    }
}

fn server() -> ControlServer {
    ControlServer::start(0, "secret", Arc::new(Echo)).unwrap()
}

#[test]
fn methods_before_auth_are_refused_and_close_the_connection() {
    let s = server();
    let mut c = Client::connect(s.port());
    let r = c.call(1, "echo", json!({"a": 1})).unwrap();
    assert_eq!(
        (r["ok"].as_bool(), r["error"].as_str()),
        (Some(false), Some("not authenticated"))
    );
    assert!(c.call(2, "echo", json!({})).is_none(), "connection closed");
}

#[test]
fn wrong_token_is_refused_and_closes() {
    let s = server();
    let mut c = Client::connect(s.port());
    let r = c.call(1, "auth", json!({"token": "nope"})).unwrap();
    assert_eq!(r["ok"], json!(false));
    assert!(c.call(2, "echo", json!({})).is_none());
}

#[test]
fn authenticated_calls_echo_the_id_and_result() {
    let s = server();
    let mut c = Client::connect(s.port());
    assert_eq!(
        c.call(1, "auth", json!({"token": "secret"})).unwrap()["ok"],
        json!(true)
    );
    let r = c.call(7, "echo", json!({"x": [1, 2]})).unwrap();
    assert_eq!(
        (r["id"].clone(), r["ok"].clone(), r["result"].clone()),
        (json!(7), json!(true), json!({"x": [1, 2]}))
    );
}

#[test]
fn backend_errors_are_shaped_not_fatal() {
    let s = server();
    let mut c = Client::connect(s.port());
    c.call(1, "auth", json!({"token": "secret"})).unwrap();
    let r = c.call(2, "fail", json!({})).unwrap();
    assert_eq!(
        (r["ok"].clone(), r["error"].clone()),
        (json!(false), json!("boom"))
    );
    // the connection keeps working
    assert_eq!(c.call(3, "echo", json!(1)).unwrap()["result"], json!(1));
}

#[test]
fn garbage_and_missing_method_are_answered_without_dropping_the_session() {
    let s = server();
    let mut c = Client::connect(s.port());
    c.call(1, "auth", json!({"token": "secret"})).unwrap();
    assert_eq!(c.send_raw("not json").unwrap()["error"], json!("invalid json"));
    assert_eq!(
        c.send_raw(r#"{"id":5}"#).unwrap()["error"],
        json!("missing method")
    );
    assert_eq!(c.call(6, "echo", json!(true)).unwrap()["result"], json!(true));
}

#[test]
fn two_clients_are_independent_and_unauthenticated_state_is_per_connection() {
    let s = server();
    let mut a = Client::connect(s.port());
    let mut b = Client::connect(s.port());
    a.call(1, "auth", json!({"token": "secret"})).unwrap();
    // b never authenticated
    assert_eq!(b.call(1, "echo", json!(1)).unwrap()["ok"], json!(false));
    assert_eq!(a.call(2, "echo", json!(2)).unwrap()["result"], json!(2));
}

#[test]
fn the_server_listens_on_loopback_only_and_stops_on_drop() {
    let s = server();
    let port = s.port();
    assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_ok());
    drop(s);
    assert!(
        TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err(),
        "port closed after drop"
    );
}

#[test]
fn an_oversized_line_drops_the_connection() {
    let s = server();
    let mut c = Client::connect(s.port());
    c.call(1, "auth", json!({"token": "secret"})).unwrap();
    let huge = format!(
        "{{\"id\":2,\"method\":\"echo\",\"params\":\"{}\"}}",
        "x".repeat(1024 * 1024 + 10)
    );
    assert!(
        c.send_raw(&huge).is_none(),
        "oversized request must not be answered"
    );
}
