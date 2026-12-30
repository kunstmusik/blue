use super::*;

#[test]
fn coalesces_each_profile_and_drains_every_pending_profile() {
    let queue = Queue::<3>::default();
    queue.save(0, Arc::from(&b"old"[..]));
    queue.save(2, Arc::from(&b"source"[..]));
    queue.save(0, Arc::from(&b"new"[..]));
    queue.close();

    let mut writes = Vec::new();
    run(&queue, "test", |profile, bytes| {
        writes.push((profile, bytes.to_vec()))
    });
    assert_eq!(writes, [(0, b"new".to_vec()), (2, b"source".to_vec()),]);
}

fn poison(queue: &Queue<3>) {
    assert!(
        std::panic::catch_unwind(|| {
            let _pending = queue.state.lock().unwrap();
            panic!("simulate a panic while holding the layout queue");
        })
        .is_err()
    );
}

#[test]
fn poisoned_queue_never_publishes_pending_layouts() {
    let queue = Queue::<3>::default();
    queue.save(0, Arc::from(&b"pending"[..]));
    poison(&queue);

    assert!(!queue.save(0, Arc::from(&b"new"[..])));
    queue.flush();
    queue.close();
    run(&queue, "test", |_, _| {
        panic!("published a layout from a poisoned queue")
    });
}

#[test]
fn shutdown_wakes_a_waiter_whose_lock_became_poisoned() {
    use std::{sync::mpsc, time::Duration};

    let queue = Arc::new(Queue::<3>::default());
    let (waiting, started) = mpsc::sync_channel(1);
    let (finished, stopped) = mpsc::sync_channel(1);
    let thread = thread::spawn({
        let queue = queue.clone();
        move || {
            let mut waiting = Some(waiting);
            let result = queue.wait_while(|pending| {
                if let Some(waiting) = waiting.take() {
                    waiting.send(()).unwrap();
                }
                !pending.closed && pending.is_empty()
            });
            finished.send(result.is_err()).unwrap();
        }
    });

    // The mutex cannot be poisoned by this thread until the waiter has
    // released it inside the condition wait.
    started.recv_timeout(Duration::from_secs(5)).unwrap();
    poison(&queue);
    let mut writer = Writer {
        queue,
        thread: Some(thread),
    };
    let worker = writer.stop().unwrap();
    assert!(stopped.recv_timeout(Duration::from_secs(5)).unwrap());
    worker.join().unwrap();
}

#[test]
fn saves_during_publication_replace_only_their_slot_and_drain_on_close() {
    let queue = Queue::<3>::default();
    assert!(queue.save(0, Arc::from([1])));
    assert!(queue.save(2, Arc::from([2])));
    let mut writes = Vec::new();
    run(&queue, "test", |slot, bytes| {
        writes.push((slot, bytes[0]));
        if writes.len() == 1 {
            assert!(queue.save(0, Arc::from([3])));
            assert!(queue.save(1, Arc::from([4])));
            assert!(queue.save(0, Arc::from([5])));
            assert!(queue.save(2, Arc::from([6])));
            queue.close();
            assert!(!queue.save(1, Arc::from([7])));
        }
    });
    assert_eq!(writes, [(0, 1), (2, 2), (0, 5), (1, 4), (2, 6)]);
}
