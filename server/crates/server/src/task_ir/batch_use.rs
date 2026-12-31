//! 批量使用 (owner request 2026-12-14): which item scripts may run many times
//! in one command.
//!
//! A batch runs the ordinary single use again and again inside one
//! transaction, so it is limited to scripts whose whole effect lands on the
//! actor: experience, 元神, 声望, gold, items and timed effects. Scripts that
//! move the actor, open a window or a dialogue, change the equipment in the
//! 生活技能 grid, or spawn something keep their one-at-a-time use.

use super::{IrScript, TaskIrCatalogue};

/// Functions that give the actor something; a batchable script calls one.
const GRANTS: [&str; 11] = [
    "AddExp",
    "AddNumen",
    "AddFame",
    "AddHonor",
    "AddFlagTime",
    "AddPetExp",
    "AddRecover",
    "DropItem",
    "GiveGold",
    "GiveItem",
    "GiveTaskItem",
];

/// Reads, messages and item-profile setters that may go with them.
const HARMLESS: [&str; 22] = [
    "AddEffect",
    "CheckDate",
    "CheckTime",
    "CmpPetLevel",
    "GetClassLevel",
    "GetClassType",
    "GetCombItemKind",
    "GetCombItemNum",
    "GetFlagTime",
    "GetHonor",
    "GetItemNum",
    "GetLevel",
    "GetMapPk",
    "GetNumen",
    "GetProfession",
    "GetSex",
    "MsgLog",
    "Random",
    "SendMsgToSpc",
    "SendMsgToWorld",
    "SetItemDate",
    "SetItemFlag",
];

/// `UseItem(0)` keeps the item; the batch stops there (`session::item_batch`).
const KEEP_OR_CONSUME: &str = "UseItem";

impl TaskIrCatalogue {
    /// Whether the item script `id` may run as a 批量使用.
    pub(crate) fn item_script_allows_batch(&self, id: &str) -> bool {
        self.script(id).is_some_and(allows_batch)
    }
}

fn allows_batch(script: &IrScript) -> bool {
    let mut grants = false;
    for instruction in &script.instructions {
        match instruction.op.as_str() {
            "proc" | "end_proc" | "if" | "end_if" | "return" | "call" | "goto" | "label"
            | "let" | "comment" => {}
            "host_call" => {
                let name = instruction.host_name.as_str();
                let gives = GRANTS.contains(&name);
                if !gives && !HARMLESS.contains(&name) && name != KEEP_OR_CONSUME {
                    return false;
                }
                grants |= gives;
            }
            // A handoff to a dialogue, or anything this list does not know.
            _ => return false,
        }
    }
    grants
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn pills_and_packages_batch_but_travel_dialogue_and_crafting_items_do_not() {
        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = TaskIrCatalogue::load(&data).expect("task IR");
        let allowed =
            |name: &str| catalogue.item_script_allows_batch(&format!(r"task\物品\{name}.txt"));

        // Act
        let batchable = [
            "经验丹",
            "元神丹",
            "大元神丹",
            "声望丹",
            "小破包",
            "大麻包",
            "初级药包",
            "五级药包",
            "循环任务宝盒",
            "月饼礼盒",
            "冥心丹",
            "补血丹",
            "宠物经验丹",
        ]
        .map(|name| (name, allowed(name)));
        let single = [
            "回城符",
            "回城卷轴",
            "七星符",
            "尺素仙笺",
            "仙侣风云榜",
            "人物变身符",
            "五行金之符",
            "属性洗点卷轴",
            "三次飞升丹",
            "召集令",
            "烟花",
            "组队召唤符",
            // 离线托管 is gone from 3.0: the item is refused and stays.
            "托管丹",
            "没有这个物品",
        ]
        .map(|name| (name, allowed(name)));

        // Assert
        assert_eq!(batchable.map(|(name, _)| (name, true)), batchable);
        assert_eq!(single.map(|(name, _)| (name, false)), single);
    }
}
