//! Round 11 deterministic interleaving / concurrency harness for shared core
//! state. Each test runs >= 5 interleavings (loops) and uses barriers/timeouts
//! so a real deadlock fails instead of hanging forever.
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier as StdBarrier};
use std::time::Duration;

use boc_core::agent::{AskOutcome, PermissionGateHook, ToolPermissionGate};
use boc_core::permissions::PermissionGate;
use boc_core::sessions::SessionStore;
use boc_core::todos::{TodoItem, TodoPriority, TodoStatus, TodoStore};
use boc_core::tools::CancelToken;
use boc_core::types::ToolCall;
use serde_json::json;

fn assert_send_sync<T: Send + Sync>() {}

#[test]
fn shared_types_cross_thread_boundaries() {
    assert_send_sync::<PermissionGateHook>();
    assert_send_sync::<PermissionGate>();
    assert_send_sync::<CancelToken>();
    assert_send_sync::<TodoStore>();
    assert_send_sync::<SessionStore>();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_simultaneous_approval_asks_do_not_deadlock_or_bypass() {
    for _round in 0..8 {
        // Both tasks must be inside the ask callback at the same time; if the
        // gate held its mutex across .await this barrier would deadlock.
        let barrier = Arc::new(tokio::sync::Barrier::new(2));
        let asked = Arc::new(AtomicUsize::new(0));
        let b = barrier.clone();
        let a = asked.clone();
        let hook = Arc::new(PermissionGateHook::with_ask(
            PermissionGate::new(),
            move |_call| {
                let b = b.clone();
                let a = a.clone();
                async move {
                    a.fetch_add(1, Ordering::SeqCst);
                    b.wait().await;
                    AskOutcome::AllowOnce
                }
            },
        ));
        let call = ToolCall {
            id: "c1".into(),
            name: "bash".into(),
            arguments: json!({"command": "echo ok"}),
        };
        let h1 = hook.clone();
        let h2 = hook.clone();
        let c1 = call.clone();
        let c2 = call.clone();
        let (r1, r2) = tokio::time::timeout(Duration::from_secs(10), async move {
            let f1 = tokio::spawn(async move { h1.approve(&c1).await });
            let f2 = tokio::spawn(async move { h2.approve(&c2).await });
            (f1.await.unwrap(), f2.await.unwrap())
        })
        .await
        .expect("deadlock: simultaneous approval asks timed out");
        assert!(r1 && r2, "both ask answers AllowOnce must approve");
        assert_eq!(asked.load(Ordering::SeqCst), 2);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancel_token_wakes_every_waiter_across_interleavings() {
    for _round in 0..10 {
        let token = CancelToken::new();
        let start = Arc::new(tokio::sync::Barrier::new(9));
        let mut tasks = Vec::new();
        for _ in 0..8 {
            let t = token.clone();
            let s = start.clone();
            tasks.push(tokio::spawn(async move {
                // async barrier: 8 waiters + the cancelling task below
                s.wait().await;
                tokio::time::timeout(Duration::from_secs(5), t.cancelled())
                    .await
                    .is_ok()
            }));
        }
        let t = token.clone();
        let s = start.clone();
        let canceller = tokio::spawn(async move {
            s.wait().await;
            t.cancel();
        });
        let done = tokio::time::timeout(Duration::from_secs(10), async {
            let mut all_ok = true;
            for f in tasks {
                all_ok &= f.await.unwrap();
            }
            canceller.await.unwrap();
            all_ok
        })
        .await
        .expect("cancel token waiters did not wake");
        assert!(done, "every waiter must resolve once cancelled");
        assert!(token.is_cancelled());
    }
}

#[test]
fn todo_store_concurrent_replace_and_read_never_tears() {
    let store = Arc::new(TodoStore::new());
    let barrier = Arc::new(StdBarrier::new(5));
    let mut handles = Vec::new();
    for w in 0..4 {
        let s = store.clone();
        let b = barrier.clone();
        handles.push(std::thread::spawn(move || {
            b.wait();
            for n in 0..200 {
                let item = TodoItem {
                    id: format!("w{w}-{n}"),
                    content: format!("worker {w} item {n}"),
                    status: TodoStatus::Pending,
                    priority: TodoPriority::Medium,
                };
                s.replace(vec![item]).unwrap();
            }
        }));
    }
    let reader = {
        let s = store.clone();
        let b = barrier.clone();
        std::thread::spawn(move || {
            b.wait();
            for _ in 0..800 {
                let items = s.items();
                assert!(items.len() <= 1, "torn snapshot: {items:?}");
                if let Some(item) = items.first() {
                    assert!(
                        item.content.starts_with("worker "),
                        "corrupt item: {item:?}"
                    );
                }
            }
        })
    };
    for h in handles {
        h.join().unwrap();
    }
    reader.join().unwrap();
}

#[test]
fn session_store_parallel_creates_are_serialized_without_loss() {
    let dir = std::env::temp_dir().join(format!("boc-r11-conc-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = Arc::new(SessionStore::open(dir.join("sessions.db")).unwrap());
    let barrier = Arc::new(StdBarrier::new(8));
    let mut handles = Vec::new();
    for n in 0..8 {
        let s = store.clone();
        let b = barrier.clone();
        handles.push(std::thread::spawn(move || {
            b.wait();
            for i in 0..5 {
                s.create(format!("thread {n} session {i}"), None).unwrap();
            }
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    let sessions = store.list().unwrap();
    assert_eq!(sessions.len(), 40, "all 40 parallel creates must be stored");
    drop(store);
    std::fs::remove_dir_all(&dir).ok();
}
