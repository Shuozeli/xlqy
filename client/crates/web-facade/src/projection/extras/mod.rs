//! Projection of the extended gameplay systems (`ExtrasView`): 排行榜, 摆摊,
//! 生活技能配方, 任务 ID/提示/重置能力, 仇人/黑名单, 角色扩展资料, 反馈回复,
//! 服务端打开面板请求, and XLQY 3.0 (`V3View`).

mod v3;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;
use xlqy_core::world::WorldSnapshot;

pub use v3::{
    V3EnchantView, V3MapRecView, V3RealmView, V3RecipeView, V3TimedTierView, V3TitleView,
    V3TowerRowView, V3View,
};

use crate::WebClient;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct RankingRowView {
    pub c0: String,
    pub c1: String,
    pub c2: String,
    pub c3: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct RankingView {
    pub open: bool,
    pub loading: bool,
    pub category: u8,
    pub title: String,
    pub columns: Vec<String>,
    pub rows: Vec<RankingRowView>,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct VendingListingView {
    pub slot: u8,
    pub name: String,
    pub quantity: u32,
    pub unit_price: f64,
    pub icon_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct VendingWordView {
    pub author: String,
    pub word: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct VendingView {
    pub on_sale: bool,
    pub sale_ad: String,
    pub sale_items: Vec<super::ItemRowView>,
    pub viewing: bool,
    pub seller_id: String,
    pub seller_name: String,
    pub advertisement: String,
    pub listings: Vec<VendingListingView>,
    pub words: Vec<VendingWordView>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct CraftRecipeView {
    pub action: u8,
    pub operation: String,
    pub recipe: String,
    pub output_name: String,
    pub output_qty: u32,
    pub required_skill: String,
    pub required_level: u8,
    pub ingredients: String,
    pub available: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct TaskExtraView {
    pub id: String,
    pub title: String,
    pub can_reset: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct ResourceNodeView {
    pub id: String,
    pub name: String,
    /// `0` Item, `1` Dig, `2` Gather.
    pub kind: u8,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct ExtrasView {
    pub ranking: RankingView,
    pub vending: VendingView,
    pub craft_recipes: Vec<CraftRecipeView>,
    pub craft_status: String,
    pub task_extras: Vec<TaskExtraView>,
    pub enemies: Vec<super::FriendRowView>,
    pub blocked: Vec<super::FriendRowView>,
    pub open_panel_request: String,
    pub feedback_answer: String,
    pub char_meta: Vec<super::StatRowView>,
    pub portrait: u32,
    pub enhance_prompt: String,
    pub craft_prompt_active: bool,
    pub craft_prompt_action: u8,
    pub craft_prompt_ok: bool,
    pub craft_prompt_text: String,
    pub resources: Vec<ResourceNodeView>,
    pub v3: V3View,
}

fn friend_rows(rows: &[xlqy_core::world::FriendRow]) -> Vec<super::FriendRowView> {
    rows.iter()
        .map(|f| super::FriendRowView {
            name: f.name.clone(),
            presence: f
                .online_client
                .indicator(f.online)
                .unwrap_or(xlqy_core::tr!("离线"))
                .to_owned(),
        })
        .collect()
}

fn char_meta(world: &WorldSnapshot) -> Vec<super::StatRowView> {
    let c = &world.char;
    let stat = |label: &str, value: String| super::StatRowView {
        label: label.to_owned(),
        value,
    };
    let none_label = xlqy_core::tr!("无");
    vec![
        stat(
            xlqy_core::tr!("称号"),
            if c.active_title.is_empty() {
                c.title.clone()
            } else {
                c.active_title.clone()
            },
        ),
        stat(
            xlqy_core::tr!("境界"),
            xlqy_core::titles::ascension_title(c.asc_class, c.asc_path).to_owned(),
        ),
        stat(
            xlqy_core::tr!("帮派"),
            if c.guild_name.is_empty() {
                none_label.into()
            } else {
                format!("{} {}", c.guild_name, c.guild_title)
            },
        ),
        stat(xlqy_core::tr!("元神"), c.numen.to_string()),
        stat(xlqy_core::tr!("声望"), c.fame.to_string()),
        stat(xlqy_core::tr!("体力"), format!("{}/{}", c.thew[0], c.thew[1])),
        stat(
            xlqy_core::tr!("怒气"),
            format!("{}/{}", c.dander[0], c.dander[1]),
        ),
        stat(
            xlqy_core::tr!("火攻/抗"),
            format!("{}/{}", c.fire[0], c.fire[1]),
        ),
        stat(
            xlqy_core::tr!("雷攻/抗"),
            format!("{}/{}", c.thunder[0], c.thunder[1]),
        ),
        stat(
            xlqy_core::tr!("冰攻/抗"),
            format!("{}/{}", c.ice[0], c.ice[1]),
        ),
        stat(
            xlqy_core::tr!("毒攻/抗"),
            format!("{}/{}", c.poison[0], c.poison[1]),
        ),
        stat(
            xlqy_core::tr!("伴侣"),
            if c.married {
                c.partner.clone()
            } else {
                xlqy_core::tr!("未婚").into()
            },
        ),
        stat(
            xlqy_core::tr!("师父"),
            if c.master.is_empty() {
                none_label.into()
            } else {
                c.master.clone()
            },
        ),
        stat(
            xlqy_core::tr!("徒弟"),
            if c.prentice.is_empty() {
                none_label.into()
            } else {
                c.prentice.clone()
            },
        ),
        stat(
            xlqy_core::tr!("战斗点/生活点"),
            format!("{}/{}", c.fight_pts, c.live_pts),
        ),
    ]
}

pub fn project_extras(client: &WebClient) -> Option<ExtrasView> {
    let world = client.world()?;
    let r = &client.game().ranking;
    let ranking = RankingView {
        open: r.open,
        loading: r.loading,
        category: r.category as u8,
        title: r.category.title().to_owned(),
        columns: r.category.columns().iter().map(|c| (*c).to_owned()).collect(),
        rows: r
            .rows
            .iter()
            .map(|row| RankingRowView {
                c0: row.cells[0].clone(),
                c1: row.cells[1].clone(),
                c2: row.cells[2].clone(),
                c3: row.cells[3].clone(),
            })
            .collect(),
        error: r.error.clone(),
    };

    let names = client.display_names();
    let sale_items = super::items::slots(&world.sale, world, names);
    let (viewing, seller_id, seller_name, advertisement, listings) = match world.vending.as_ref() {
        Some(v) => (
            true,
            v.seller_id.clone(),
            v.seller_name.clone(),
            v.advertisement.clone(),
            v.listings
                .iter()
                .map(|l| VendingListingView {
                    slot: l.slot,
                    name: names.display(&l.item.name).to_owned(),
                    quantity: u32::try_from(l.item.qty.max(1)).unwrap_or(1),
                    unit_price: l.unit_price as f64,
                    icon_id: super::item_icon_id(&l.item.icon),
                })
                .collect(),
        ),
        None => (false, String::new(), String::new(), String::new(), Vec::new()),
    };
    let words = world
        .vending_words
        .as_ref()
        .map(|ws| {
            ws.words
                .iter()
                .map(|w| VendingWordView {
                    author: w.author.clone(),
                    word: w.word.clone(),
                })
                .collect()
        })
        .unwrap_or_default();

    let sep = xlqy_core::tr!("、");
    let craft_recipes = world
        .craft_recipes
        .iter()
        .map(|def| CraftRecipeView {
            action: def.action,
            operation: def.operation.clone(),
            recipe: def.recipe.clone(),
            output_name: names.display(&def.output_item_name).to_owned(),
            output_qty: u32::from(def.output_quantity),
            required_skill: def.required_skill.clone(),
            required_level: def.required_skill_level,
            ingredients: def
                .ingredients
                .iter()
                .map(|i| format!("{}×{}", names.display(&i.item_name), i.quantity))
                .collect::<Vec<_>>()
                .join(sep),
            available: def.available,
        })
        .collect();

    let craft_status = world
        .craft_result
        .as_ref()
        .map(|cr| {
            if cr.ok {
                xlqy_core::tr!(
                    "{}：{}×{}",
                    cr.operation,
                    names.display(&cr.output_item),
                    cr.quantity
                )
            } else {
                cr.reason.clone()
            }
        })
        .unwrap_or_default();

    let task_extras = world
        .quests
        .iter()
        .map(|q| TaskExtraView {
            id: q.id.clone(),
            title: q.title.clone(),
            can_reset: xlqy_core::world::can_give_up(&q.id),
        })
        .collect();

    let (craft_prompt_active, craft_prompt_action, craft_prompt_ok, craft_prompt_text) =
        match client.game().craft_prompt.as_ref() {
            Some((action, ok, text)) => (true, *action, *ok, text.clone()),
            None => (false, 0, false, String::new()),
        };

    let resources = world
        .entities
        .iter()
        .filter_map(|e| {
            let kind = match e.interaction {
                xlqy_core::EntityInteraction::Dig => 1,
                xlqy_core::EntityInteraction::Gather => 2,
                xlqy_core::EntityInteraction::Item
                    if !matches!(e.kind.as_str(), "item" | "floor_item") =>
                {
                    0
                }
                _ => return None,
            };
            Some(ResourceNodeView {
                id: e.id.clone(),
                name: names.display(&e.name).to_owned(),
                kind,
                x: e.x as f32,
                y: e.y as f32,
            })
        })
        .collect();

    Some(ExtrasView {
        ranking,
        vending: VendingView {
            on_sale: world.on_sale,
            sale_ad: world.sale_ad.clone(),
            sale_items,
            viewing,
            seller_id,
            seller_name,
            advertisement,
            listings,
            words,
        },
        craft_recipes,
        craft_status,
        task_extras,
        enemies: friend_rows(&world.enemies),
        blocked: friend_rows(&world.blocked),
        open_panel_request: client.game().open_panel_request.clone().unwrap_or_default(),
        feedback_answer: client.game().feedback_answer.clone().unwrap_or_default(),
        char_meta: char_meta(world),
        portrait: u32::try_from(world.char.portrait.max(0)).unwrap_or(0),
        enhance_prompt: client.game().enhance_prompt.clone().unwrap_or_default(),
        craft_prompt_active,
        craft_prompt_action,
        craft_prompt_ok,
        craft_prompt_text,
        resources,
        v3: v3::project_v3(client.game().v3.as_ref()),
    })
}
