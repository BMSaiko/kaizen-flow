use kf_test::env_guard::{lock, CentralRoot};
use std::panic::catch_unwind;

#[test]
fn reentry_on_the_same_thread_panics_and_the_lock_is_reusable_after_drop() {
    let central = CentralRoot::new("nest-first");
    assert!(catch_unwind(|| CentralRoot::new("nest-second")).is_err());
    assert!(catch_unwind(lock).is_err());
    drop(central);

    let held = lock();
    assert!(catch_unwind(lock).is_err());
    assert!(catch_unwind(|| CentralRoot::new("nest-under-lock")).is_err());
    drop(held);

    assert!(CentralRoot::new("nest-again").is_dir());
}
