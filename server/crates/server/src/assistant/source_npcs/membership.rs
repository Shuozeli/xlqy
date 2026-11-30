use xlqy3_shared::models::{EntityKind, NpcInstance};

/// GameMain.cpp RecvMapNpc populates m_NpcList. Player pets and summons are
/// embedded in KmSpc/KmMpc, not members of that list. Do not additionally filter
/// by life, hostility or city: GetBossNpc/GetAttackNpc do not do so.
pub(in crate::assistant) fn in_source_npc_list(npc: &NpcInstance) -> bool {
    !matches!(
        npc.entity_kind,
        EntityKind::Player | EntityKind::Pet | EntityKind::Summon
    )
}
