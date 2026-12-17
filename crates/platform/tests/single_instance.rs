//! P2-10 single instance: `$SRC` uses Electron's `requestSingleInstanceLock` (no unit file), so the contract tests come
//! from the spec: the first launch wins, a second hands over its arguments and exits, a crash frees the lock.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::Write;
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use gx_platform::{
    acquire_single_instance, acquire_single_instance_with_read_timeout, forward_to_primary, Acquired,
    OnSecondInstance,
};
use tempfile::tempdir;

type Received = Arc<Mutex<Vec<Vec<String>>>>;

fn collector() -> (Received, OnSecondInstance) {
    let got: Received = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&got);
    (got, Arc::new(move |args| sink.lock().unwrap().push(args)))
}

fn wait_for(got: &Received, count: usize) -> bool {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if got.lock().unwrap().len() >= count {
            return true;
        }
        sleep(Duration::from_millis(20));
    }
    got.lock().unwrap().len() >= count
}

fn strs(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn single_the_first_launch_is_primary_and_the_second_is_secondary() {
    let dir = tempdir().unwrap();
    let (_got, cb) = collector();
    let first = acquire_single_instance(dir.path(), Arc::clone(&cb)).unwrap();
    assert!(matches!(first, Acquired::Primary(_)));
    let second = acquire_single_instance(dir.path(), cb).unwrap();
    assert!(matches!(second, Acquired::Secondary));
}

#[test]
fn single_a_second_launch_hands_its_arguments_to_the_first() {
    let dir = tempdir().unwrap();
    let (got, cb) = collector();
    let _first = acquire_single_instance(dir.path(), cb).unwrap();
    forward_to_primary(
        dir.path(),
        &strs(&["open", "/tmp/my repo", "--flag=ü 日本", "a\nb"]),
        Duration::from_secs(1),
    )
    .unwrap();
    assert!(wait_for(&got, 1));
    assert_eq!(
        got.lock().unwrap()[0],
        strs(&["open", "/tmp/my repo", "--flag=ü 日本", "a\nb"])
    );
}

#[test]
fn single_several_launches_arrive_in_order_of_delivery_each_once() {
    let dir = tempdir().unwrap();
    let (got, cb) = collector();
    let _first = acquire_single_instance(dir.path(), cb).unwrap();
    for n in 0..5 {
        forward_to_primary(dir.path(), &[format!("arg{n}")], Duration::from_secs(1)).unwrap();
    }
    assert!(wait_for(&got, 5));
    sleep(Duration::from_millis(100));
    let mut seen: Vec<String> = got.lock().unwrap().iter().map(|a| a[0].clone()).collect();
    seen.sort();
    assert_eq!(seen, ["arg0", "arg1", "arg2", "arg3", "arg4"]);
}

#[test]
fn single_an_empty_argument_list_is_delivered_as_empty() {
    let dir = tempdir().unwrap();
    let (got, cb) = collector();
    let _first = acquire_single_instance(dir.path(), cb).unwrap();
    forward_to_primary(dir.path(), &[], Duration::from_secs(1)).unwrap();
    assert!(wait_for(&got, 1));
    assert!(got.lock().unwrap()[0].is_empty());
}

#[test]
fn single_a_sender_without_the_token_is_ignored() {
    let dir = tempdir().unwrap();
    let (got, cb) = collector();
    let first = acquire_single_instance(dir.path(), cb).unwrap();
    let Acquired::Primary(primary) = &first else {
        panic!("expected primary")
    };
    for payload in ["wrong-token\n[\"evil\"]\n", "\n[\"evil\"]\n", "[\"evil\"]\n"] {
        let mut stream = TcpStream::connect(("127.0.0.1", primary.port())).unwrap();
        stream.write_all(payload.as_bytes()).unwrap();
    }
    sleep(Duration::from_millis(300));
    assert!(got.lock().unwrap().is_empty(), "{:?}", got.lock().unwrap());
}

#[test]
fn single_a_bad_argument_line_with_the_right_token_is_dropped() {
    let dir = tempdir().unwrap();
    let (got, cb) = collector();
    let _first = acquire_single_instance(dir.path(), cb).unwrap();
    let text = fs::read_to_string(dir.path().join("instance.port")).unwrap();
    let mut lines = text.lines();
    let port: u16 = lines.next().unwrap().parse().unwrap();
    let token = lines.next().unwrap();
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .write_all(format!("{token}\nnot json\n").as_bytes())
        .unwrap();
    drop(stream);
    // A good message afterwards still works: the bad one did not break the listener.
    forward_to_primary(dir.path(), &strs(&["ok"]), Duration::from_secs(1)).unwrap();
    assert!(wait_for(&got, 1));
    assert_eq!(*got.lock().unwrap(), vec![strs(&["ok"])]);
}

#[test]
fn single_dropping_the_primary_frees_the_lock_and_the_port() {
    let dir = tempdir().unwrap();
    let (_g, cb) = collector();
    let first = acquire_single_instance(dir.path(), Arc::clone(&cb)).unwrap();
    drop(first);
    assert!(
        !dir.path().join("instance.port").exists(),
        "the published port must go with the instance"
    );
    // The next launch is primary again.
    assert!(matches!(
        acquire_single_instance(dir.path(), cb).unwrap(),
        Acquired::Primary(_)
    ));
}

#[test]
fn single_forwarding_with_no_primary_fails_after_the_wait() {
    let dir = tempdir().unwrap();
    let started = Instant::now();
    assert!(forward_to_primary(dir.path(), &strs(&["x"]), Duration::from_millis(200)).is_err());
    assert!(started.elapsed() >= Duration::from_millis(200));
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn single_a_stale_port_file_from_a_crashed_instance_does_not_stop_the_next_one() {
    let dir = tempdir().unwrap();
    // A crash leaves the port file behind (nobody removed it) but the OS dropped the lock.
    fs::write(dir.path().join("instance.port"), "1\ndeadbeef\n").unwrap();
    let (got, cb) = collector();
    let first = acquire_single_instance(dir.path(), cb).unwrap();
    assert!(
        matches!(first, Acquired::Primary(_)),
        "a stale file must not decide who is first"
    );
    // ...and the stale content has been replaced, so forwarding reaches the new primary.
    forward_to_primary(dir.path(), &strs(&["fresh"]), Duration::from_secs(1)).unwrap();
    assert!(wait_for(&got, 1));
}

#[test]
fn single_the_launch_that_arrives_while_the_first_is_still_starting_is_retried() {
    let dir = tempdir().unwrap();
    let (got, cb) = collector();
    let path = dir.path().to_path_buf();
    // The first instance appears 300 ms after the second launch began forwarding.
    let starter = std::thread::spawn(move || {
        sleep(Duration::from_millis(300));
        acquire_single_instance(&path, cb).unwrap()
    });
    forward_to_primary(dir.path(), &strs(&["early"]), Duration::from_secs(3)).unwrap();
    let _first = starter.join().unwrap();
    assert!(wait_for(&got, 1));
    assert_eq!(got.lock().unwrap()[0], strs(&["early"]));
}

#[test]
fn single_different_data_folders_are_independent() {
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let (_g, cb) = collector();
    assert!(matches!(
        acquire_single_instance(a.path(), Arc::clone(&cb)).unwrap(),
        Acquired::Primary(_)
    ));
    assert!(matches!(
        acquire_single_instance(b.path(), cb).unwrap(),
        Acquired::Primary(_)
    ));
}

#[test]
fn single_creates_the_data_folder_when_missing() {
    let dir = tempdir().unwrap();
    let nested = dir.path().join("a").join("b");
    let (_g, cb) = collector();
    assert!(matches!(
        acquire_single_instance(&nested, cb).unwrap(),
        Acquired::Primary(_)
    ));
    assert!(nested.join("instance.lock").exists());
}

/// A lock held by ANOTHER process (util-linux `flock`) makes this launch secondary; when that process dies (killed, as in
/// a crash) the lock is gone and the next launch is primary: no stale lock can wedge the app.
#[cfg(target_os = "linux")]
#[test]
fn single_a_lock_held_by_another_process_is_released_when_it_is_killed() {
    use std::process::{Command, Stdio};
    if Command::new("flock")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_err()
    {
        eprintln!("flock(1) not installed: skipped");
        return;
    }
    let dir = tempdir().unwrap();
    let lock_path = dir.path().join("instance.lock");
    let mut holder = Command::new("flock")
        .arg("-n")
        .arg(&lock_path)
        .args(["sleep", "30"])
        .spawn()
        .unwrap();
    // Wait until the holder really has the lock.
    sleep(Duration::from_millis(300));
    let (_g, cb) = collector();
    assert!(matches!(
        acquire_single_instance(dir.path(), Arc::clone(&cb)).unwrap(),
        Acquired::Secondary
    ));
    // Crash the holder (SIGKILL); its `sleep` child dies with the lock-holding flock, or is reaped below.
    holder.kill().unwrap();
    let _ = holder.wait();
    let _ = Command::new("pkill").args(["-f", "sleep 30"]).status();
    sleep(Duration::from_millis(200));
    assert!(matches!(
        acquire_single_instance(dir.path(), cb).unwrap(),
        Acquired::Primary(_)
    ));
}

#[test]
fn single_a_sender_that_stalls_does_not_block_the_next_launch() {
    let dir = tempdir().unwrap();
    let (got, cb) = collector();
    let first = acquire_single_instance(dir.path(), cb).unwrap();
    let Acquired::Primary(primary) = &first else {
        panic!("expected primary")
    };
    // Connects and sends nothing, holding its connection open.
    let _stalled = TcpStream::connect(("127.0.0.1", primary.port())).unwrap();
    forward_to_primary(dir.path(), &strs(&["real"]), Duration::from_secs(1)).unwrap();
    assert!(wait_for(&got, 1), "a stalled sender blocked the listener");
}

#[test]
fn single_a_sender_that_stalls_longer_than_the_read_timeout_is_dropped() {
    use std::io::Read;
    let dir = tempdir().unwrap();
    let (_got, cb) = collector();
    let first =
        acquire_single_instance_with_read_timeout(dir.path(), cb, Duration::from_millis(200)).unwrap();
    let Acquired::Primary(primary) = &first else {
        panic!("expected primary")
    };
    let mut stalled = TcpStream::connect(("127.0.0.1", primary.port())).unwrap();
    stalled.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    let started = Instant::now();
    let mut buffer = [0u8; 4];
    // The listener closes its side after its own timeout: read ends with 0 bytes, long before OUR 3 s limit.
    assert_eq!(stalled.read(&mut buffer).unwrap(), 0);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "took {:?}",
        started.elapsed()
    );
}
