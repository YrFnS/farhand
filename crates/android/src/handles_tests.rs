use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

#[test]
fn a_closed_or_made_up_number_finds_nothing() {
    let registry = Registry::new();
    let handle = registry.open("node");
    assert_eq!(registry.get(handle).as_deref(), Some(&"node"));
    assert!(registry.close(handle));
    assert!(registry.get(handle).is_none());
    assert!(registry.close(handle), "closing twice is fine");
    for made_up in [0, -1, i64::MIN, i64::MAX] {
        assert!(registry.get(made_up).is_none());
        assert!(!registry.close(made_up));
    }
}

#[test]
fn a_number_of_one_kind_is_never_one_of_another() {
    let (nodes, viewers) = (Registry::new(), Registry::new());
    let node = nodes.open(1);
    let viewer = viewers.open(2);
    assert_ne!(node, viewer);
    assert!(viewers.get(node).is_none());
    // Nor is a freed number given out again.
    nodes.close(node);
    assert_ne!(nodes.open(3), node);
}

struct Counted(Arc<AtomicUsize>);

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn a_value_in_use_outlives_its_closing() {
    let dropped = Arc::new(AtomicUsize::new(0));
    let registry = Registry::new();
    let handle = registry.open(Owned::new(Counted(dropped.clone())));
    let in_use = registry.get(handle).unwrap();
    registry.close(handle);
    assert_eq!(dropped.load(Ordering::SeqCst), 0);
    drop(in_use);
    assert_eq!(dropped.load(Ordering::SeqCst), 1);
}

#[test]
fn a_value_may_close_another_as_it_ends() {
    static REGISTRY: Registry<Chain> = Registry::new();
    struct Chain(Option<i64>);
    impl Drop for Chain {
        fn drop(&mut self) {
            if let Some(next) = self.0 {
                REGISTRY.close(next);
            }
        }
    }
    let last = REGISTRY.open(Chain(None));
    let first = REGISTRY.open(Chain(Some(last)));
    REGISTRY.close(first);
    assert!(REGISTRY.get(last).is_none());
}
