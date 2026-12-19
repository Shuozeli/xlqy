use super::*;

fn origin(address: &str) -> LoginOrigin {
    let mut headers = HeaderMap::new();
    headers.insert("x-forwarded-for", address.parse().unwrap());
    LoginOrigin::from_headers(&headers)
}

/// `count` wrong passwords that the guard let through.
fn fail(guard: &LoginGuard, from: LoginOrigin, account: &str, count: usize, now: Instant) {
    for _ in 0..count {
        let _ = guard
            .begin(from, account, now)
            .unwrap_or_else(|wait| panic!("waits {wait:?}"));
    }
}

#[test]
fn five_wrong_passwords_make_that_address_wait_a_minute() {
    // Arrange
    let (guard, now) = (LoginGuard::default(), Instant::now());
    fail(&guard, origin("192.0.2.1"), "player", 5, now);

    // Act
    let refused = guard.begin(origin("192.0.2.1"), "player", now).err();
    let later = guard.begin(origin("192.0.2.1"), "player", now + PAIR_WAIT);

    // Assert
    assert_eq!(refused, Some(PAIR_WAIT));
    assert!(later.is_ok());
}

#[test]
fn the_wait_doubles_up_to_a_quarter_of_an_hour() {
    // Arrange
    let (guard, mut now) = (LoginGuard::default(), Instant::now());
    fail(&guard, origin("192.0.2.1"), "player", 4, now);

    // Act
    let waits: Vec<u64> = (0..6)
        .map(|_| {
            fail(&guard, origin("192.0.2.1"), "player", 1, now);
            let wait = guard
                .begin(origin("192.0.2.1"), "player", now)
                .err()
                .unwrap();
            now += wait;
            wait.as_secs()
        })
        .collect();

    // Assert
    assert_eq!(waits, [60, 120, 240, 480, 900, 900]);
}

#[test]
fn guessing_does_not_lock_the_owner_or_the_neighbour_out() {
    // Arrange
    let (guard, now) = (LoginGuard::default(), Instant::now());
    fail(&guard, origin("192.0.2.1"), "player", 5, now);

    // Act
    let owner = guard.begin(origin("198.51.100.7"), "player", now);
    let neighbour = guard.begin(origin("192.0.2.1"), "other", now);

    // Assert
    assert!(owner.is_ok());
    assert!(neighbour.is_ok());
}

#[test]
fn a_right_password_clears_the_count() {
    // Arrange
    let (guard, now) = (LoginGuard::default(), Instant::now());
    fail(&guard, origin("192.0.2.1"), "player", 4, now);
    let attempt = guard
        .begin(origin("192.0.2.1"), "player", now)
        .unwrap_or_else(|_| panic!());

    // Act
    guard.succeeded(attempt);

    // Assert
    fail(&guard, origin("192.0.2.1"), "player", 5, now);
}

#[test]
fn an_attempt_that_never_checked_the_password_does_not_count() {
    // Arrange
    let (guard, now) = (LoginGuard::default(), Instant::now());

    // Act
    for _ in 0..200 {
        let attempt = guard
            .begin(origin("192.0.2.1"), "player", now)
            .unwrap_or_else(|_| panic!());
        guard.not_checked(attempt);
    }

    // Assert
    fail(&guard, origin("192.0.2.1"), "player", 5, now);
}

#[test]
fn one_address_trying_many_accounts_waits() {
    // Arrange
    let (guard, now) = (LoginGuard::default(), Instant::now());
    for index in 0..ADDRESS_FAILURES {
        fail(
            &guard,
            origin("192.0.2.1"),
            &format!("player{index}"),
            1,
            now,
        );
    }

    // Act
    let refused = guard.begin(origin("192.0.2.1"), "fresh", now).err();
    let later = guard.begin(origin("192.0.2.1"), "fresh", now + WINDOW);

    // Assert
    assert_eq!(refused, Some(WINDOW));
    assert!(later.is_ok());
}

#[test]
fn many_addresses_on_one_account_wait_but_its_own_address_does_not() {
    // Arrange
    let (guard, now) = (LoginGuard::default(), Instant::now());
    let home = origin("198.51.100.7");
    guard.succeeded(
        guard
            .begin(home, "player", now)
            .unwrap_or_else(|_| panic!()),
    );
    for index in 0..ACCOUNT_FAILURES {
        fail(
            &guard,
            origin(&format!("192.0.2.{index}")),
            "player",
            1,
            now,
        );
    }

    // Act
    let stranger = guard.begin(origin("203.0.113.9"), "player", now).err();
    let owner = guard.begin(home, "player", now);

    // Assert
    assert_eq!(stranger, Some(WINDOW));
    assert!(owner.is_ok());
}

#[test]
fn the_address_is_the_one_the_proxy_wrote() {
    // Arrange
    let forged = origin("203.0.113.1, 192.0.2.1");

    // Act
    let (plain, mapped) = (origin("192.0.2.1"), origin("::ffff:192.0.2.1"));

    // Assert
    assert_eq!(forged, plain);
    assert_eq!(mapped, plain);
    assert_eq!(origin("2001:db8:1:2::1"), origin("2001:db8:1:2:ffff::9"));
    assert_ne!(origin("2001:db8:1:2::1"), origin("2001:db8:1:3::1"));
    assert_eq!(
        LoginOrigin::from_headers(&HeaderMap::new()),
        LoginOrigin(None)
    );
}

#[test]
fn the_tables_stay_bounded() {
    // Arrange
    let (guard, now) = (LoginGuard::default(), Instant::now());

    // Act
    for index in 0..(MAX_ENTRIES as u32 + 500) {
        let address = std::net::Ipv4Addr::from(0x0a00_0000 + index);
        fail(
            &guard,
            origin(&address.to_string()),
            &format!("p{index}"),
            1,
            now,
        );
    }

    // Assert
    let tables = guard.lock();
    assert!(tables.pairs.len() <= MAX_ENTRIES);
    assert!(tables.addresses.len() <= MAX_ENTRIES);
    assert!(tables.accounts.len() <= MAX_ENTRIES);
}

#[test]
fn the_message_rounds_the_wait_up_to_minutes() {
    // Act
    let messages = [1, 60, 61, 900].map(|seconds| wait_message(Duration::from_secs(seconds)));

    // Assert
    assert_eq!(messages[0], "密码输错次数太多，请1分钟后再试");
    assert_eq!(messages[1], "密码输错次数太多，请1分钟后再试");
    assert_eq!(messages[2], "密码输错次数太多，请2分钟后再试");
    assert_eq!(messages[3], "密码输错次数太多，请15分钟后再试");
}

#[test]
fn per_ip_concurrent_limit_allows_three_distinct_accounts_and_reconnects() {
    let guard = Arc::new(LoginGuard::default());
    let ip_a = origin("203.0.113.10");
    let ip_b = origin("203.0.113.11");

    let lease_1 = guard.acquire_active_session(ip_a, "acct1").expect("1st");
    let lease_2 = guard.acquire_active_session(ip_a, "acct2").expect("2nd");
    let lease_3 = guard.acquire_active_session(ip_a, "acct3").expect("3rd");
    assert_eq!(lease_3.active_accounts(), 3);

    // 4th distinct account from the same IP is refused.
    assert_eq!(guard.acquire_active_session(ip_a, "acct4").err(), Some(3));

    // Same account reconnecting / taking over from the same IP is allowed.
    let lease_1_re = guard
        .acquire_active_session(ip_a, "acct1")
        .expect("reconnect same account");
    assert_eq!(lease_1_re.active_accounts(), 3);

    // Another IP is completely independent.
    let _lease_b = guard
        .acquire_active_session(ip_b, "acct4")
        .expect("other IP");

    // Dropping one unique account frees the slot.
    drop(lease_2);
    let lease_4 = guard
        .acquire_active_session(ip_a, "acct4")
        .expect("slot freed");
    assert_eq!(lease_4.active_accounts(), 3);

    // Direct local connections (no proxy header) are unrestricted.
    let direct = LoginOrigin::default();
    let _d1 = guard.acquire_active_session(direct, "d1").unwrap();
    let _d2 = guard.acquire_active_session(direct, "d2").unwrap();
    let _d3 = guard.acquire_active_session(direct, "d3").unwrap();
    let _d4 = guard.acquire_active_session(direct, "d4").unwrap();

    drop((lease_1, lease_1_re, lease_3, lease_4));
}
