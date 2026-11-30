#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompanionCommand {
    Attack {
        map_id: String,
        target_id: String,
    },
    Move {
        map_id: String,
        x: u16,
        y: u16,
    },
    /// Plain left click (`GameMain.cpp:667-686`): the owner's `m_Spc.m_Object`.
    /// An empty target clears it; the owner's own walk/attack is separate.
    CombatObject {
        map_id: String,
        target_id: String,
    },
}
