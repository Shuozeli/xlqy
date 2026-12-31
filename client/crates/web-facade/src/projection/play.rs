use xlqy_core::assistant::runtime_text::{phase_label, stop_reason_label};
use xlqy_core::world::{ShopCurrency, WorldSnapshot};
use xlqy_core::{chat_route, chat_window_label, ChatRoute, DialogueNodeKind};

use super::{
    AssistantView, DialogueView, NavTargetView, NavigationView, PlayView, ShopRowView, ShopView,
    StatRowView,
};
use crate::game::{NavTarget, Panel};
use crate::WebClient;

/// Chat lines kept in the text view.
pub const CHAT_LINES: usize = 40;

fn target(target: NavTarget) -> NavTargetView {
    marked(target, String::new())
}

/// A current-map NPC row with its ! / ? task mark.
fn marked(target: NavTarget, mark: String) -> NavTargetView {
    NavTargetView {
        mark,
        where_text: format!(
            "{},{}",
            (target.point.0 as i32) / 128,
            (target.point.1 as i32) / 64
        ),
        name: target.name,
    }
}

/// The row as shown: the NPC's display name for this session (i18n). The
/// row index, not the name, addresses the NPC in commands.
fn shown(client: &WebClient, mut row: NavTarget) -> NavTarget {
    row.name = client.display_names().display(&row.name).to_owned();
    row
}

fn navigation(client: &WebClient, world: &WorldSnapshot) -> NavigationView {
    let navigator = client.game().navigator();
    NavigationView {
        status: client.navigation_status(),
        active: navigator.is_active(),
        map: world.char.map.clone(),
        map_loaded: client.game().map().is_some(),
        map_npcs: client
            .map_npc_targets()
            .into_iter()
            .map(|row| {
                let mark = client.task_mark_text(&row.name);
                marked(shown(client, row), mark)
            })
            .collect(),
        nearby: client
            .nearby_npc_targets()
            .into_iter()
            .map(|row| {
                let mark = client.task_mark_text(&row.name);
                marked(shown(client, row), mark)
            })
            .collect(),
        portals: client.portal_targets().into_iter().map(target).collect(),
        maps: client.known_maps(),
        browse_map: client
            .browsed_map()
            .map_or_else(String::new, |browse| browse.name.clone()),
        browse_loaded: client
            .browsed_map()
            .is_some_and(|browse| browse.resource.is_some()),
        browse_npcs: client
            .browse_npc_targets()
            .into_iter()
            .map(target)
            .collect(),
        route: client.route_maps(),
    }
}

fn dialogue(world: &WorldSnapshot) -> Option<DialogueView> {
    let convo = world.convo.as_ref()?;
    Some(DialogueView {
        // English sessions get a localized `Name:` speaker line from the
        // server (the `speaker` field stays the Chinese identity); Chinese
        // sessions keep showing the source speaker as before.
        speaker: convo
            .presentation
            .speaker_text
            .strip_suffix(':')
            .map_or_else(|| convo.speaker.clone(), str::to_owned),
        text: convo.text.clone(),
        choices: convo
            .choices
            .iter()
            .map(|choice| choice.display_text())
            .collect(),
        awaiting_reply: convo.requires_response,
        wants_input: convo.kind == DialogueNodeKind::Input,
        can_cancel: convo.allow_cancel
            && matches!(
                convo.kind,
                DialogueNodeKind::ChoiceTable | DialogueNodeKind::Input
            ),
        portrait: convo.presentation.resolved_portrait.clone(),
    })
}

fn shop(client: &WebClient, world: &WorldSnapshot) -> Option<ShopView> {
    if client.game().panel() != &Panel::Shop {
        return None;
    }
    let shop = world.shop.as_ref()?;
    let rows = shop
        .items
        .iter()
        .map(|entry| {
            let unit = match entry.currency {
                ShopCurrency::ItemGold => xlqy_core::tr!("钱"),
                _ => xlqy_core::tr!("金"),
            };
            let visual = world
                .item_defs
                .iter()
                .find(|def| def.name == entry.item_name)
                .map_or("", |def| def.visual_asset_id.as_str());
            ShopRowView {
                name: entry.item_name.clone(),
                price: format!("{}{unit}", entry.unit_price),
                icon_id: super::items::icon_id(visual),
                available: entry.available,
                max_quantity: u32::from(xlqy_core::entry_buy_quantity_limit(world, entry)),
            }
        })
        .collect();
    let title = if shop.npc_name.is_empty() {
        xlqy_core::tr!("商店").to_owned()
    } else {
        xlqy_core::tr!("{}的商店", xlqy_core::i18n::display_name(&shop.npc_name))
    };
    let balance = if shop.kind == xlqy_core::ShopKind::Cash {
        let amount = if xlqy_core::v3_ui::V3FeatureVisibility::default().show_yuanbao {
            world.item_gold.max(0)
        } else {
            world.char.gold.max(0)
        };
        format!("{amount}{}", xlqy_core::tr!("钱"))
    } else {
        String::new()
    };
    Some(ShopView {
        title,
        rows,
        balance,
    })
}

fn assistant(client: &WebClient) -> AssistantView {
    let config = super::project_assistant_config(client.game().assistant_editor());
    let Some(state) = client.game().assistant.as_ref() else {
        return AssistantView {
            status: xlqy_core::tr!("仙侣助手尚未同步").into(),
            config,
            ..Default::default()
        };
    };
    let mut status = phase_label(state.phase).to_owned();
    if let Some(reason) = stop_reason_label(state.reason).filter(|_| !state.run_checkbox_checked) {
        status = format!("{status}（{reason}）");
    }
    let row = |label: &str, value: String| StatRowView {
        label: label.into(),
        value,
    };
    let statistics = state.statistics.as_ref().map_or_else(Vec::new, |stats| {
        vec![
            row(xlqy_core::tr!("时长"), xlqy_core::tr!("{}分钟", stats.running_ms / 60_000)),
            row(xlqy_core::tr!("击杀"), stats.kills.to_string()),
            row(xlqy_core::tr!("经验"), stats.experience.to_string()),
            row("死亡", stats.deaths.to_string()),
            row(xlqy_core::tr!("拾取"), stats.pickup_attempts.to_string()),
        ]
    });
    AssistantView {
        synchronized: true,
        running: state.run_checkbox_checked,
        status,
        statistics,
        config,
    }
}

fn chat(world: &WorldSnapshot) -> Vec<String> {
    let lines: Vec<String> = world
        .chat_log
        .iter()
        .filter_map(|line| match chat_route(line.channel)? {
            ChatRoute::ChatWindow => Some(chat_window_label(line, &world.char.name)),
            ChatRoute::SystemLog => Some(xlqy_core::tr!("【系】{}", line.text)),
            ChatRoute::GmBanner => Some(format!("【GM】{}", line.text)),
        })
        .collect();
    let skip = lines.len().saturating_sub(CHAT_LINES);
    lines.into_iter().skip(skip).collect()
}

/// The in-world gameplay projection.
pub fn project_play(client: &WebClient, world: &WorldSnapshot) -> PlayView {
    PlayView {
        navigation: navigation(client, world),
        dialogue: dialogue(world),
        shop: shop(client, world),
        warehouse_open: matches!(client.game().panel(), Panel::Warehouse { .. }),
        assistant: assistant(client),
        notices: client.game().notices().map(str::to_owned).collect(),
        chat: chat(world),
        social: super::project_social(world),
        map_asset: client.wanted_map_asset().unwrap_or_default().to_owned(),
        log: super::project_log(client.game().log(), world),
        welfare: super::project_welfare(client.game().welfare()),
        afk: super::project_afk(client.game().afk()),
        mailbox: super::project_mailbox(client.game().mailbox()),
        celebration: super::project_celebration(client.game().celebration()),
        tasks: super::project_tasks(world, client.display_names()),
    }
}
