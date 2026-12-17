//! What 开始 needs in the box, and how the bag fills it.

use crate::craft_start::{popup, recipe_listed, CRAFT_SLOTS};
use crate::event::ServerAction;
use crate::model::{Modal, SlotRef, UiModel};
use crate::world::{CraftPhase, CraftRecipeDef, ItemInstance, WorldSnapshot};

/// The most pieces one 开始 asks for (`C2sCraft.quantity`).
const MAX_PIECES: u32 = 99;

/// 认主 … 销毁, 分解, 精炼 and 镶嵌 work on what the player puts in.
pub fn needs_item(action: u8) -> bool {
    action >= 10
}

/// 烹饪/酿酒/制药/炼丹: the operations whose quantity the server accepts.
pub(super) fn repeats(action: u8) -> bool {
    matches!(action, 5..=8)
}

/// Whether the server still works on the last 开始: the running piece, or a
/// finished one with more to come.
pub fn craft_running(world: &WorldSnapshot) -> bool {
    world.craft_result.as_ref().is_some_and(|result| {
        result.phase == CraftPhase::Pending || (result.ok && result.remaining > 0)
    })
}

/// The recipe 开始 runs: the selected row of the list the window shows.
pub(super) fn selected_recipe<'a>(
    model: &UiModel,
    world: &'a WorldSnapshot,
) -> Option<&'a CraftRecipeDef> {
    let action = model.craft_operation.min(20);
    let listed: Vec<_> = world
        .craft_recipes
        .iter()
        .filter(|recipe| recipe.action == action && recipe_listed(&world.skills, recipe))
        .collect();
    listed
        .get(model.craft_recipe.min(listed.len().saturating_sub(1)))
        .copied()
}

/// The materials of one piece; a name listed twice needs one stack for both.
fn needs(recipe: &CraftRecipeDef) -> Vec<(&str, i64)> {
    let mut needs: Vec<(&str, i64)> = Vec::new();
    for ingredient in &recipe.ingredients {
        let quantity = i64::from(ingredient.quantity.max(1));
        match needs
            .iter_mut()
            .find(|(name, _)| *name == ingredient.item_name)
        {
            Some((_, total)) => *total += quantity,
            None => needs.push((&ingredient.item_name, quantity)),
        }
    }
    needs
}

/// The server takes no unidentified material, and no 神器 one for gear.
fn usable(recipe: &CraftRecipeDef, item: &ItemInstance, name: &str) -> bool {
    item.name == name && !item.unidentified && (recipe.action > 4 || item.item_class <= 3)
}

/// The moves that fill the box for a recipe, and the box after them.
#[derive(Debug)]
pub(super) struct Staged {
    pub moves: Vec<ServerAction>,
    pub craft: Vec<ItemInstance>,
}

/// The server takes each material of one piece from one box stack, so stacks
/// count apart unless they merge.
fn pieces(craft: &[ItemInstance], recipe: &CraftRecipeDef, name: &str, each: i64) -> i64 {
    craft
        .iter()
        .filter(|item| usable(recipe, item, name))
        .map(|item| item.qty / each)
        .sum()
}

fn free_slot(craft: &[ItemInstance]) -> Option<u32> {
    (0..CRAFT_SLOTS as u32).find(|slot| !craft.iter().any(|item| item.i == i64::from(*slot)))
}

/// Bring what `count` pieces of `recipe` still need from the bag. What the
/// player put in himself is used first; then plain and bound stacks, so a
/// better one is never spent unasked. `Err` names what is missing.
pub(super) fn stage(
    world: &WorldSnapshot,
    recipe: &CraftRecipeDef,
    count: u32,
) -> Result<Staged, String> {
    let count = i64::from(count.max(1));
    let mut craft = world.craft.clone();
    let mut moves = Vec::new();
    for (name, each) in needs(recipe) {
        let mut stacks: Vec<&ItemInstance> = world
            .bag
            .iter()
            .filter(|item| item.qty > 0 && usable(recipe, item, name))
            .collect();
        stacks.sort_by_key(|item| (item.item_class, item.quality, !item.bound, item.i));
        while pieces(&craft, recipe, name, each) < count {
            let have = pieces(&craft, recipe, name, each);
            // One stack that is enough saves moving several.
            let pick = stacks
                .iter()
                .position(|item| have + item.qty / each >= count)
                .or_else(|| (!stacks.is_empty()).then_some(0));
            let Some(pick) = pick else {
                let owned: i64 = world
                    .bag
                    .iter()
                    .chain(&world.craft)
                    .filter(|item| item.name == name)
                    .map(|item| item.qty)
                    .sum();
                let shown = crate::i18n::display_name(name);
                return Err(if owned < each * count {
                    crate::tr!("缺少材料：{}（有 {}，要 {}）", shown, owned, each * count)
                } else {
                    crate::tr!("{}的品质不同或还没鉴定，凑不够一叠 {} 个", shown, each)
                });
            };
            let item = stacks.remove(pick);
            let Ok(from) = u32::try_from(item.i) else {
                continue;
            };
            let to = match craft.iter_mut().find(|in_box| in_box.stacks_with(item)) {
                Some(in_box) => {
                    in_box.qty += item.qty;
                    in_box.i.max(0) as u32
                }
                None => {
                    let slot = free_slot(&craft)
                        .ok_or_else(|| crate::tr!("生活技能物品栏已满").to_owned())?;
                    craft.push(ItemInstance {
                        i: i64::from(slot),
                        ..item.clone()
                    });
                    slot
                }
            };
            moves.push(ServerAction::MoveItem {
                from: SlotRef::Bag(from),
                to: SlotRef::LifeSkill(to),
            });
        }
    }
    Ok(Staged { moves, craft })
}

/// How many pieces the box and the bag are enough for, 0 to 99.
pub fn max_pieces(world: &WorldSnapshot, recipe: &CraftRecipeDef) -> u8 {
    let (mut low, mut high) = (0, MAX_PIECES);
    while low < high {
        let middle = (low + high).div_ceil(2);
        if stage(world, recipe, middle).is_ok() {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    low as u8
}

/// Why 开始 can do nothing now, or `None` when it works. A client shows this
/// beside the disabled button.
pub fn blocked_reason(model: &UiModel, world: &WorldSnapshot) -> Option<String> {
    let action = model.craft_operation.min(20);
    if craft_running(world) {
        return Some(crate::tr!("正在使用生活技能，请稍候").into());
    }
    if world.item_locked {
        return Some(crate::tr!("物品已经加锁，无法使用生活技能。").into());
    }
    if needs_item(action) {
        let items = world.craft.len();
        if items == 0 {
            return Some(crate::tr!("请先放入物品").into());
        }
        // 镶嵌 opens its own list; the others ask their own question.
        return match popup(action, String::new(), items) {
            Some(Modal::Notice { msg, .. }) => Some(msg),
            _ => None,
        };
    }
    let Some(recipe) = selected_recipe(model, world) else {
        return Some(crate::tr!("没有能做的配方：先学会对应的生活技能，或提高技能等级").into());
    };
    if !recipe.available {
        return Some(crate::tr!("没有这种配方").into());
    }
    match stage(world, recipe, 1) {
        Err(reason) => Some(reason),
        Ok(staged) if staged.craft.len() >= CRAFT_SLOTS => {
            Some(crate::tr!("生活技能物品栏已满，无法使用生活技能。").into())
        }
        Ok(_) => None,
    }
}
