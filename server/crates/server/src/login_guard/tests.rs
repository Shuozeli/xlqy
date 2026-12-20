use super::*;

#[test]
fn header_adapter_reads_last_forwarded_entry_and_handles_empty() {
    let mut headers = HeaderMap::new();
    headers.insert("x-forwarded-for", "203.0.113.1, 192.0.2.1".parse().unwrap());
    assert_eq!(
        origin_from_headers(&headers).ip_string().as_deref(),
        Some("192.0.2.1")
    );
    assert_eq!(origin_from_headers(&HeaderMap::new()), LoginOrigin::direct());
}

#[test]
fn the_message_rounds_the_wait_up_to_minutes() {
    let messages = [1, 60, 61, 900].map(|seconds| wait_message(Duration::from_secs(seconds)));

    assert_eq!(messages[0], "密码输错次数太多，请1分钟后再试");
    assert_eq!(messages[1], "密码输错次数太多，请1分钟后再试");
    assert_eq!(messages[2], "密码输错次数太多，请2分钟后再试");
    assert_eq!(messages[3], "密码输错次数太多，请15分钟后再试");
}

#[test]
fn ip_limit_message_matches_default_guard_cap() {
    let guard = LoginGuard::default();
    assert_eq!(
        guard.config().max_concurrent_accounts_per_ip,
        Some(MAX_CONCURRENT_ACCOUNTS_PER_IP)
    );
    assert_eq!(ip_limit_message(), "同一IP最多同时登录3个账号");
}
