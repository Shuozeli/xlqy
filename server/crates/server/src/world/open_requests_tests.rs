use super::*;

#[test]
fn the_list_of_one_receiver_is_short_and_one_sender_counts_once() {
    // Arrange
    let until = Instant::now() + OPEN_REQUEST_TTL;
    let mut requests = OpenRequests::default();
    for sender in ["甲", "乙", "丙", "丁", "戊"] {
        assert!(requests.open("队长", sender, until));
    }

    // Act
    let repeated = requests.open("队长", "乙", until);
    let one_more = requests.open("队长", "己", until);
    let elsewhere = requests.open("别人", "己", until);

    // Assert
    assert!(repeated && elsewhere);
    assert!(!one_more);
    assert_eq!(requests.senders("队长"), ["甲", "乙", "丙", "丁", "戊"]);
}

#[test]
fn a_repeated_request_does_not_buy_more_time() {
    // Arrange
    let start = Instant::now();
    let mut requests = OpenRequests::default();
    requests.open("队长", "甲", start + Duration::from_secs(60));
    requests.open("队长", "甲", start + Duration::from_secs(110));

    // Act
    let ended = requests.expire(start + Duration::from_secs(60));

    // Assert
    assert_eq!(ended, [("队长".to_string(), "甲".to_string())]);
    assert!(requests.is_empty());
}

#[test]
fn a_new_name_keeps_the_requests_on_both_ends() {
    // Arrange
    let mut requests = OpenRequests::default();
    requests.insert("旧名".into(), "甲".into());
    requests.insert("乙".into(), "旧名".into());

    // Act
    requests.rename("旧名", "新名");

    // Assert
    assert!(requests.has("新名", "甲"));
    assert!(requests.has("乙", "新名"));
    assert!(!requests.waits_for_another("旧名", "无"));
}
