//! RES-L4 on Linux: all threads take their memory from one store. A file of its own, because the setting is the whole process's.
#![cfg(all(target_os = "linux", target_env = "gnu"))]
#![allow(clippy::unwrap_used)]

#[test]
fn a_block_of_another_thread_comes_from_the_same_store() {
    gx_platform::share_one_store();
    let block = std::thread::spawn(|| vec![1_u8; 1000]).join().unwrap();
    // The first store is the region the kernel names `[heap]`; every other one lies in a region without a name.
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap();
    let heap = maps.lines().find(|l| l.ends_with("[heap]")).unwrap();
    let (from, to) = heap.split_whitespace().next().unwrap().split_once('-').unwrap();
    let edge = |text: &str| usize::from_str_radix(text, 16).unwrap();
    assert!(
        (edge(from)..edge(to)).contains(&(block.as_ptr() as usize)),
        "{heap}"
    );
}
