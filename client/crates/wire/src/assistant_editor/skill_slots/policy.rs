/// Original Assistant.cpp: AutoUseSkill has six entries, AutoSkill four.
pub const fn skill_slot_count(support: bool) -> usize {
    if support {
        4
    } else {
        6
    }
}
