//! 生活技能「开始」button: KmCombined::CombItem (GameClient Combined.cpp:304-412).
//!
//! The original first returns silently while the Combined box is empty,
//! refuses a full box, then picks the operation's popup: the KmInputBox
//! quantity prompt for 烹饪/酿酒/制药/炼丹, a plain `ShowMessage` notice for
//! a wrong item count, otherwise `ShowMessage(Buf, OnBeginClick)`, the
//! KmMessageBox 确定/取消 confirm with the operation's own sentence. On OK,
//! BeginItem sends `合成 <action> <recipe name>`; operations without a recipe
//! list (认主, 复活, 驯化, 修理, 鉴定, 销毁) send an empty name
//! (KmCombined::GetName returns "" for an empty list, Combined.cpp:296-302).
use crate::event::ServerAction;
use crate::model::{Modal, ModalOwner};

/// Craft-box capacity checked by CombItem (`GetCount() >= 32`).
pub const CRAFT_SLOTS: usize = 32;

/// `Craft.action` of the 强化 confirm OK (KmCombined::RealEnhanceItem),
/// appended after the 21 Combined operations 0..=20.
pub const ENHANCE_ACTION: u8 = 21;

/// Operations that send a selected recipe section. 分解, 精炼, 炼化 and 升华
/// list fixed pseudo-sections in the original, but the server works on the
/// first item in the box (GameMain.cpp:14637-14665, 15382, 15482), so like
/// 认主/复活/驯化/修理/鉴定/销毁 and 强化 they send the empty name (ITEM-01).
/// 镶嵌 (12) keeps its gem section.
pub fn needs_recipe(action: u8) -> bool {
    matches!(action, 0..=9 | 12)
}

/// 炼化 (14) and 升华 (15) build their confirm from the cost tables
/// (Combined.cpp CheckRefine / CheckSublime, 1187-1282). The remake keeps
/// those tables on the server, so a single-item 开始 asks the server for the
/// sentence ([`ServerAction::CraftPrompt`]) the way the 强化 confirm works.
pub fn server_prompt(action: u8, items: usize) -> Option<ServerAction> {
    (matches!(action, 14 | 15) && items == 1).then_some(ServerAction::CraftPrompt { action })
}

/// The server's answer to [`server_prompt`]: the cost confirm whose 确定
/// starts the operation, or the original refusal as a notice. An empty
/// sentence (the box emptied meanwhile) has no popup.
pub fn craft_prompt(action: u8, ok: bool, sentence: String) -> Option<Modal> {
    if sentence.is_empty() {
        return None;
    }
    Some(if ok {
        Modal::Confirm {
            owner: ModalOwner::Craft,
            msg: sentence,
            on_ok: ServerAction::Craft {
                action,
                recipe: String::new(),
                quantity: 1,
            },
        }
    } else {
        Modal::Notice {
            owner: ModalOwner::Craft,
            msg: sentence,
        }
    })
}

/// `ShowMessage(Buf, OnEnhanceClick)` for the server's 欧冶子 sentence: the
/// KmMessageBox whose 确定 runs RealEnhanceItem. An empty sentence (no item in
/// the box) only opens the window, so it has no popup.
pub fn enhance_confirm(sentence: String) -> Option<Modal> {
    (!sentence.is_empty()).then(|| Modal::Confirm {
        owner: ModalOwner::Craft,
        msg: sentence,
        on_ok: ServerAction::Craft {
            action: ENHANCE_ACTION,
            recipe: String::new(),
            quantity: 1,
        },
    })
}

/// The 开始 click on the Combined window: the selected operation, its
/// selected available recipe (or the empty name for the recipe-less
/// operations) and how many Combined slots are occupied.
pub fn request(view: &crate::LifeSkillView) -> Option<crate::UiEvent> {
    let action = view.selected_operation;
    // CombItem (Combined.cpp:309-314): after the empty-box return, a locked
    // inventory refuses every life skill (ITEM-05).
    if view.item_locked && view.slots.iter().any(Option::is_some) {
        return Some(crate::UiEvent::ShowNotice(
            crate::tr!("物品已经加锁，无法使用生活技能。").into(),
        ));
    }
    let recipe = if needs_recipe(action) {
        let selected = view.recipes.get(view.selected_recipe);
        selected.filter(|recipe| recipe.available)?.recipe.clone()
    } else {
        String::new()
    };
    let items = view.slots.iter().flatten().count().min(usize::from(u8::MAX)) as u8;
    Some(crate::UiEvent::StartCraft { action, recipe, items })
}

/// The popup CombItem raises for `action` with `items` occupied craft slots,
/// or `None` when the original does nothing.
pub fn popup(action: u8, recipe: String, items: usize) -> Option<Modal> {
    if action > 20 || items == 0 || (needs_recipe(action) && recipe.is_empty()) {
        return None;
    }
    let notice = |msg: &str| {
        Some(Modal::Notice {
            owner: ModalOwner::Craft,
            msg: msg.into(),
        })
    };
    if items >= CRAFT_SLOTS {
        return notice(crate::tr!("生活技能物品栏已满，无法使用生活技能。"));
    }
    let msg = match action {
        0 => crate::tr!("确定用材料开始制造头戴物品吗？"),
        1 => crate::tr!("确定用材料开始制造腕戴物品吗？"),
        2 => crate::tr!("确定用材料开始制造身穿物品吗？"),
        3 => crate::tr!("确定用材料开始制造脚穿物品吗？"),
        4 => crate::tr!("确定用材料开始制造武器吗？"),
        5..=8 => {
            return Some(Modal::CraftQuantityInput {
                owner: ModalOwner::Craft,
                prompt: crate::tr!("输入制造数量：").into(),
                action,
                recipe,
            })
        }
        9 => crate::tr!("确定开始合成么？"),
        10 if items > 1 => return notice(crate::tr!("一次只能分解一件装备")),
        10 => crate::tr!("确定对装备进行分解吗？"),
        11 if items > 1 => return notice(crate::tr!("一次只能精炼一种材料")),
        11 => crate::tr!("确定开始精炼吗？"),
        12 => crate::tr!("确定对装备进行镶嵌吗？"),
        13 if items != 1 => return notice(crate::tr!("一次只能认主一件物品")),
        13 => crate::tr!("确定要进行滴血认主吗？"),
        14 if items != 1 => return notice(crate::tr!("一次只能炼化一件物品")),
        15 if items != 1 => return notice(crate::tr!("一次只能升华一件物品")),
        // The cost confirm comes from the server (`server_prompt`).
        14 | 15 => return None,
        16 => crate::tr!("确定对宠物进行复活吗？"),
        17 => crate::tr!("确定对宠物进行驯化吗？"),
        18 => crate::tr!("确定开始修理装备吗？"),
        19 => crate::tr!("确定开始鉴定物品吗？"),
        20 if items > 1 => return notice(crate::tr!("一次只能销毁一个物品")),
        _ => crate::tr!("确定开始销毁这个物品吗？"),
    };
    Some(Modal::Confirm {
        owner: ModalOwner::Craft,
        msg: msg.into(),
        on_ok: ServerAction::Craft {
            action,
            recipe,
            quantity: 1,
        },
    })
}

/// The learned level of a recipe's life skill, 0 when it is not learned.
pub(crate) fn learned_level(skills: &[crate::SkillEntry], recipe: &crate::CraftRecipeDef) -> u8 {
    skills
        .iter()
        .find(|skill| skill.name == recipe.required_skill)
        .map_or(0, |skill| skill.level.clamp(0, i64::from(u8::MAX)) as u8)
}

/// Combined.cpp:213-228 UpdateComb: operations 0-8 list only the sections of
/// a learned skill whose 等级 is at most the skill level.
pub(crate) fn recipe_listed(skills: &[crate::SkillEntry], recipe: &crate::CraftRecipeDef) -> bool {
    recipe.action > 8
        || skills
            .iter()
            .any(|skill| skill.name == recipe.required_skill)
            && learned_level(skills, recipe) >= recipe.required_skill_level
}
