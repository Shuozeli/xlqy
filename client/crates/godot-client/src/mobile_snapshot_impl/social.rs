//! Friends, teams, the guild and trading.

use std::hash::Hash;

use serde_json::{json, Value};

use super::{
    bag::project_item,
    cache::SectionCache,
    delta::{hash_of, Delta},
    prompt::project_prompt,
    Input,
};
use crate::{
    details_projection as details, details_projection::hash_items, prompt_projection,
    social_commands, ui,
};

/// Friends, teams, the guild, trading, and the question on the screen.
pub(super) fn update_social(cache: &mut SectionCache, delta: &mut Delta, input: &Input) {
    let ui_rev = input.ui_rev;
    let world = input.world;
    let model = input.model;
    // Social & Prompt (only builds `ui::ViewState` when social/modal/invite state changes!)
    let social_prompt_fp = hash_of(|h| {
        ui_rev.hash(h);
        // Who asks, not only that someone does: the next one can follow at once.
        world
            .pending_team_invitations
            .first()
            .map(|p| &p.leader)
            .hash(h);
        world
            .pending_team_applications
            .first()
            .map(|p| &p.applicant)
            .hash(h);
        world
            .pending_friend_invitations
            .first()
            .map(|p| &p.requester)
            .hash(h);
        world
            .pending_trade_invitations
            .first()
            .map(|p| &p.requester_name)
            .hash(h);
        world
            .guild
            .pending_invitations
            .first()
            .map(|p| (&p.guild_name, &p.inviter))
            .hash(h);
        for application in &world.guild.pending_applications {
            application.applicant.hash(h);
        }
        ui::player_sheet::notice(model, world).hash(h);
        world.userdata.name.hash(h);
        format!("{:?}", world.userdata.inspection_kind).hash(h);
        world.userdata.details_visible.hash(h);
        (&world.userdata.location, world.userdata.x, world.userdata.y).hash(h);
        hash_items(h, &world.userdata.bag);
        world.userdata.life.hash(h);
        hash_items(h, &world.userdata.equip);
        if let Some(guild) = &world.inspected_guild {
            (
                &guild.name,
                guild.revision,
                guild.members.len(),
                guild.notices.len(),
            )
                .hash(h);
        }
        world.team.leader.hash(h);
        (world.team.exp_mode as u8).hash(h);
        (world.team.item_mode as u8).hash(h);
        world.team.members.len().hash(h);
        for m in &world.team.members {
            m.name.hash(h);
            m.level.hash(h);
            m.hp.hash(h);
            m.is_leader.hash(h);
            xlqy_core::team_presence(m.online_client).hash(h);
        }
        world.friends.len().hash(h);
        for f in &world.friends {
            f.name.hash(h);
            (f.level, f.favor, f.other_favor, f.unread).hash(h);
            (f.online, f.online_client.indicator(f.online)).hash(h);
        }
        for f in world.enemies.iter().chain(&world.blocked) {
            (&f.name, f.online).hash(h);
        }
        (world.enemies.len(), world.blocked.len()).hash(h);
        world.guild.revision.hash(h);
        world.guild.name.hash(h);
        world.guild.level.hash(h);
        world.guild.money.hash(h);
        world.guild.fame.hash(h);
        (
            world.guild.exp,
            world.guild.member_count,
            &world.guild.master,
        )
            .hash(h);
        world.guild.members.len().hash(h);
        for m in &world.guild.members {
            m.name.hash(h);
            m.rank.hash(h);
            m.title.hash(h);
            m.contribution.hash(h);
            m.online.hash(h);
        }
        world.guild.notices.len().hash(h);
        for n in &world.guild.notices {
            n.id.hash(h);
            n.text.hash(h);
        }
        world.trade.partner.hash(h);
        world.trade.mine.gold.hash(h);
        world.trade.mine.locked.hash(h);
        world.trade.mine.confirmed.hash(h);
        hash_items(h, &world.trade.mine.items);
        world.trade.theirs.gold.hash(h);
        world.trade.theirs.locked.hash(h);
        world.trade.theirs.confirmed.hash(h);
        hash_items(h, &world.trade.theirs.items);
        world.trade.reason.hash(h);
        for e in &world.entities {
            if e.kind == "player" {
                e.id.hash(h);
                e.on_sale.hash(h);
                e.sale_ad.hash(h);
            }
        }
    });
    if cache.social_prompt_fp != social_prompt_fp || !cache.full.contains_key("social") {
        cache.social_prompt_fp = social_prompt_fp;
        let view = ui::build_view(model, world);
        let social_json = project_social(model, world, &view);
        let mut prompt_json = project_prompt(model, &view).unwrap_or(Value::Null);
        if view.server_prompt.is_none() && prompt_json.is_object() {
            prompt_json = prompt_projection::with_details(prompt_json, model, world);
        }
        for (key, value) in [("social", social_json), ("prompt", prompt_json)] {
            if cache.full.get(key) != Some(&value) {
                cache.full.insert(key.into(), value.clone());
                delta.insert(key.into(), value);
            }
        }
    }

    // Only `ui_rev` opens or closes it; the team decides what it offers.
    let player_menu = crate::player_menu::project(world, model);
    if cache.full.get("playerMenu") != Some(&player_menu) {
        cache.full.insert("playerMenu".into(), player_menu.clone());
        delta.insert("playerMenu".into(), player_menu);
    }
}

/// 帮派经验 of the next level, as the desktop guild window computes it.
pub fn guild_exp_needed(level: i64) -> i64 {
    level.pow(3) * 10
}

fn project_social(model: &ui::UiModel, world: &ui::WorldSnapshot, view: &ui::ViewState) -> Value {
    let nearby: Vec<Value> = ui::nearby_players(world)
        .into_iter()
        .enumerate()
        .map(|(idx, p)| {
            let ent = world
                .entities
                .iter()
                .find(|e| e.kind == "player" && (e.id == p.id || e.name == p.name));
            json!({
                "idx": idx,
                "id": p.id,
                "name": p.name,
                "level": p.level,
                "prof": p.prof,
                "onSale": ent.is_some_and(|e| e.on_sale),
                "saleAd": ent.map(|e| e.sale_ad.as_str()).unwrap_or(""),
            })
        })
        .collect();

    let team_members: Vec<Value> = world
        .team
        .members
        .iter()
        .enumerate()
        .map(|(idx, m)| {
            let offline = m.online_client == xlqy_core::OnlineClient::Unknown;
            let hp_pct = if m.hp[1] > 0 {
                ((m.hp[0].max(0) as f64 / m.hp[1] as f64) * 100.0).clamp(0.0, 100.0)
            } else {
                100.0
            };
            json!({
                "idx": idx,
                "name": m.name,
                "level": m.level,
                "prof": m.prof,
                "hpPct": hp_pct,
                "isLeader": m.is_leader,
                "presence": xlqy_core::team_presence(m.online_client),
                "offline": offline,
            })
        })
        .collect();

    let map_rel = |list: &[ui::FriendRow]| -> Vec<Value> {
        list.iter()
            .enumerate()
            .map(|(idx, f)| {
                json!({
                    "idx": idx,
                    "name": f.name,
                    "level": f.level,
                    "online": f.online,
                    "favor": f.favor,
                    "otherFavor": f.other_favor,
                    "unread": f.unread,
                    "presence": f.online_client.indicator(f.online),
                })
            })
            .collect()
    };

    let friends = map_rel(&world.friends);
    let enemies = map_rel(&world.enemies);
    let blocked = map_rel(&world.blocked);

    let guild = &world.guild;
    let trade = &world.trade;

    let inspected_guild = social_commands::project_inspected_guild(world, model);
    let (is_master, recruits) = social_commands::guild_powers(world);

    let user_data = view
        .user_data
        .as_ref()
        .filter(|ud| !ud.name.is_empty())
        .map(|ud| details::inspected_player(&ud.source, |item| project_item(world, item)));
    // The question that is open, with the text shown until its answer is there.
    let sheet = view.user_data.as_ref().and_then(|ud| {
        let asked = model.player_sheet.request.as_ref()?;
        let page = match asked.page {
            ui::player_sheet::SheetPage::Equipment => "equip",
            ui::player_sheet::SheetPage::Profile => "profile",
            _ => "state",
        };
        Some(json!({ "name": asked.name, "page": page, "notice": ud.notice.as_ref()? }))
    });

    json!({
        "nearby": nearby,
        "team": {
            "leader": world.team.leader,
            "isLeader": world.team.is_leader,
            "expMode": world.team.exp_mode as u8,
            "itemMode": world.team.item_mode as u8,
            "members": team_members,
        },
        "friends": friends,
        "enemies": enemies,
        "blocked": blocked,
        "inspectedGuild": inspected_guild,
        "userDataNotice": sheet,
        "userData": user_data,
        "guild": {
            "joined": !guild.name.is_empty(),
            "name": guild.name,
            "master": guild.master,
            "level": guild.level,
            "exp": [guild.exp, guild_exp_needed(guild.level)],
            "fame": guild.fame,
            "memberCap": guild.level * 10,
            "money": guild.money,
            "memberCount": guild.member_count.max(guild.members.len() as i64),
            "isMaster": is_master,
            "recruits": recruits,
            "members": social_commands::project_members(&guild.members),
            "notices": guild.notices.iter().enumerate().map(|(idx, n)| json!({
                "idx": idx,
                "id": n.id,
                "author": n.author,
                "text": n.text,
            })).collect::<Vec<_>>(),
        },
        "trade": {
            "active": !trade.partner.is_empty(),
            "partner": trade.partner,
            "mineGold": trade.mine.gold,
            "mineLocked": trade.mine.locked,
            "mineConfirmed": trade.mine.confirmed,
            "mineItems": trade.mine.items.iter().map(|it| project_item(world, it)).collect::<Vec<_>>(),
            "theirsGold": trade.theirs.gold,
            "theirsLocked": trade.theirs.locked,
            "theirsConfirmed": trade.theirs.confirmed,
            "theirsItems": trade.theirs.items.iter().map(|it| project_item(world, it)).collect::<Vec<_>>(),
            "reason": trade.reason,
        },
    })
}
