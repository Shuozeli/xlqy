use super::*;

#[test]
fn path_quota_resets_after_one_second() {
    // Arrange
    let start = Instant::now();
    let mut limiter = ResourceRequestLimiter {
        window_start: start,
        path_requests: 0,
    };
    for _ in 0..PATH_REQUESTS_PER_WINDOW {
        assert!(limiter.allow_at(ResourceKind::Path, start));
    }

    // Act
    let limited = limiter.allow_at(ResourceKind::Path, start);
    let after_reset = limiter.allow_at(ResourceKind::Path, start + WINDOW);

    // Assert
    assert!(!limited);
    assert!(after_reset);
}

#[test]
fn correlated_path_response_preserves_request_and_map_identity() {
    // Arrange
    let waypoints = [(5, 6), (30, 40)];

    // Act
    let bytes = correlated_path_frame(42, "杭州城", (40, 50), (30, 40), true, &waypoints);
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&bytes).unwrap();
    let path = wrapper.msg_as_s2c_path_response().unwrap();

    // Assert
    assert_eq!(wrapper.msg_type(), p::AnyS2c::S2cPathResponse);
    assert_eq!(path.request_id(), 42);
    assert_eq!(path.map(), Some("杭州城"));
    assert_eq!(path.request_end().unwrap().x(), 40);
    assert_eq!(path.effective_end().unwrap().x(), 30);
    assert!(path.target_was_blocked());
    assert_eq!(path.waypoints().unwrap().len(), 2);
}

#[test]
fn resource_error_is_typed_and_correlated() {
    // Arrange
    let request_id = 91;

    // Act
    let bytes = error_frame(request_id, "七星洞二层", p::ResourceErrorKind::Unauthorized);
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&bytes).unwrap();
    let error = wrapper.msg_as_s2c_resource_error().unwrap();

    // Assert
    assert_eq!(wrapper.msg_type(), p::AnyS2c::S2cResourceError);
    assert_eq!(error.request_id(), request_id);
    assert_eq!(error.map(), Some("七星洞二层"));
    assert_eq!(error.kind(), p::ResourceErrorKind::Unauthorized);
}

#[test]
fn oversized_or_malformed_resource_frame_fails_closed() {
    // Arrange
    let mut oversized = vec![0; MAX_FRAME_BODY + 5];
    oversized[..4].copy_from_slice(&((MAX_FRAME_BODY + 1) as u32).to_le_bytes());
    let malformed = vec![4, 0, 0, 0, 1, 2, 3];

    // Act
    let oversized = bounded_frame(oversized, 7, "杭州城");
    let malformed = bounded_frame(malformed, 8, "杭州城");

    // Assert
    for (bytes, id) in [(oversized, 7), (malformed, 8)] {
        let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&bytes).unwrap();
        let error = wrapper.msg_as_s2c_resource_error().unwrap();
        assert_eq!(error.request_id(), id);
        assert_eq!(error.kind(), p::ResourceErrorKind::ResponseTooLarge);
    }
}
