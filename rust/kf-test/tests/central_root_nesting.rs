use kf_test::env_guard::CentralRoot;

#[test]
fn second_live_instance_panics_and_the_guard_is_reusable_after_drop() {
    let first = CentralRoot::new("nest-first");
    let nested = std::panic::catch_unwind(|| CentralRoot::new("nest-second"));
    assert!(nested.is_err());
    drop(first);
    let again = CentralRoot::new("nest-again");
    assert!(again.is_dir());
}
