use super::OnlineClient;

#[test]
fn wire_values_round_trip_and_unknown_values_fail_closed() {
    // Arrange
    let kinds = [
        OnlineClient::Unknown,
        OnlineClient::Desktop,
        OnlineClient::Web,
    ];

    // Act
    let round_trip = kinds.map(|kind| OnlineClient::from_wire(kind.wire_value()));

    // Assert
    assert_eq!(round_trip, kinds);
    assert_eq!(OnlineClient::from_wire(9), OnlineClient::Unknown);
}

#[test]
fn indicator_names_the_client_only_while_online() {
    // Arrange
    let kinds = [
        OnlineClient::Desktop,
        OnlineClient::Web,
        OnlineClient::Unknown,
    ];

    // Act
    let online = kinds.map(|kind| kind.indicator(true));
    let offline = OnlineClient::Web.indicator(false);

    // Assert
    assert_eq!(
        online,
        [Some("客户端在线"), Some("网页端在线"), Some("在线")]
    );
    assert_eq!(offline, None);
}
