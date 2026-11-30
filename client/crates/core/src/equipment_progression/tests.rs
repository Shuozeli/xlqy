use super::*;

#[test]
fn wire_values_and_texts_match_the_server() {
    // Arrange
    let line = RefineLine {
        stat: RefineStat::from_wire(1).unwrap(),
        tier: RefineTier::from_wire(3).unwrap(),
        value: 5,
    };
    let stack = InlayStack {
        stat: InlayStat::from_wire(17).unwrap(),
        count: 3,
        bonus: 24,
    };

    // Act
    let texts = (line.text(), stack.text());

    // Assert
    assert_eq!(texts.0, "物攻 +5%（稀有）");
    assert_eq!(texts.1, "火系攻击 +24（镶嵌×3）");
    assert_eq!(RefineStat::from_wire(17), Some(RefineStat::PoisonDefense));
    assert_eq!(RefineStat::from_wire(18), None);
    assert_eq!(InlayStat::from_wire(19), Some(InlayStat::IceAttack));
    assert_eq!(InlayStat::from_wire(20), None);
    assert!(!RefineStat::FireAttack.is_percent());
}
