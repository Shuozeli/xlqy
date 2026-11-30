use super::{CacheState, Lookup};
use std::sync::Arc;

#[test]
fn forgotten_pending_result_cannot_repopulate_cache() {
    // Arrange
    let mut cache = CacheState::default();
    let uri = "xlqy://asset/item";
    let first = cache.begin(uri).unwrap();
    cache.forget(uri);
    let second = cache.begin(uri).unwrap();

    // Act
    let stale = cache.finish(uri, first, Ok((Arc::from(&b"old"[..]), None)));
    let fresh = cache.finish(uri, second, Ok((Arc::from(&b"new"[..]), None)));

    // Assert
    assert!(!stale);
    assert!(fresh);
    assert!(matches!(cache.lookup(uri), Some(Lookup::Ready(bytes, _)) if &*bytes == b"new"));
}

#[test]
fn pending_admission_is_bounded_and_forget_releases_capacity() {
    // Arrange
    let mut cache = CacheState::default();
    for index in 0..16 {
        assert!(cache.begin(&format!("xlqy://asset/{index}")).is_some());
    }

    // Act
    let rejected = cache.begin("xlqy://asset/overflow");
    cache.forget("xlqy://asset/0");
    let admitted = cache.begin("xlqy://asset/overflow");

    // Assert
    assert!(rejected.is_none());
    assert!(admitted.is_some());
    assert!(cache.has_pending());
}

#[test]
fn cache_eviction_limits_ready_bytes() {
    // Arrange
    let mut cache = CacheState::with_ready_byte_limit(4);
    let first = cache.begin("xlqy://asset/first").unwrap();
    let second = cache.begin("xlqy://asset/second").unwrap();
    let chunk: Arc<[u8]> = vec![0; 3].into();

    // Act
    cache.finish("xlqy://asset/first", first, Ok((Arc::clone(&chunk), None)));
    cache.finish("xlqy://asset/second", second, Ok((chunk, None)));

    // Assert
    assert!(cache.lookup("xlqy://asset/first").is_none());
    assert!(matches!(
        cache.lookup("xlqy://asset/second"),
        Some(Lookup::Ready(_, _))
    ));
    assert!(cache.byte_size() <= 3 + 128);
}
