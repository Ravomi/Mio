use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

fn counted() -> (Shared, Arc<AtomicUsize>) {
    let wakes = Arc::new(AtomicUsize::new(0));
    let counter = wakes.clone();
    let waker = Waker::new(move || {
        counter.fetch_add(1, Ordering::Relaxed);
    });
    (Shared::new(waker), wakes)
}

#[test]
fn clicks_are_taken_once_in_order() {
    let (shared, wakes) = counted();
    assert!(shared.take_clicks().is_empty());
    shared.click("a".into());
    shared.click("b".into());
    shared.click("a".into());
    assert_eq!(wakes.load(Ordering::Relaxed), 3);
    assert_eq!(shared.take_clicks(), ["a", "b", "a"]);
    assert!(shared.take_clicks().is_empty());
}

#[test]
fn clicks_from_other_threads_arrive() {
    let (shared, wakes) = counted();
    let shared = Arc::new(shared);
    let threads: Vec<_> = (0..4)
        .map(|i| {
            let shared = shared.clone();
            std::thread::spawn(move || shared.click(format!("task-{i}")))
        })
        .collect();
    threads.into_iter().for_each(|thread| thread.join().unwrap());
    let mut clicks = shared.take_clicks();
    clicks.sort();
    assert_eq!(clicks, ["task-0", "task-1", "task-2", "task-3"]);
    assert_eq!(wakes.load(Ordering::Relaxed), 4);
}

#[test]
fn a_permission_change_requests_one_frame() {
    let (shared, wakes) = counted();
    assert_eq!(shared.permission(), Permission::Granted);
    shared.set_permission(Permission::Granted);
    assert_eq!(wakes.load(Ordering::Relaxed), 0);
    shared.set_permission(Permission::Undetermined);
    shared.set_permission(Permission::Undetermined);
    assert_eq!(wakes.load(Ordering::Relaxed), 1);
    shared.set_permission(Permission::Denied);
    assert_eq!(shared.permission(), Permission::Denied);
    assert_eq!(wakes.load(Ordering::Relaxed), 2);
}
