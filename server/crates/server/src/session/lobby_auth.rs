use super::*;

/// Convenience: queue an S2C message for the client.
#[derive(Debug)]
pub(crate) struct AuthenticatedLobbyResult {
    pub replies: Vec<S2cMsg>,
    pub selected: Option<db::LoadedPlayer>,
}

pub(super) const SOURCE_RECONNECT_RELEASE_GRACE: Duration = Duration::from_secs(2);

/// A page refresh closes the old WebSocket and opens its replacement almost
/// immediately. The old task persists its final player snapshot before it
/// releases `owners.linked`, so rejecting the replacement on its first
/// SelectChar creates a user-visible, timing-dependent "already online" login
/// failure. Wait only for the exact same account/character owner; every other
/// ownership conflict remains an immediate rejection.
pub(super) async fn wait_for_connected_selection_release(
    world: &SharedWorld,
    account: &str,
    character: &str,
    grace: Duration,
) -> Result<()> {
    let deadline = tokio::time::Instant::now() + grace;
    loop {
        let waiting_for_same_owner = {
            let world = world.lease().await;
            match world.owners.linked.get(character) {
                Some(active) if active.account == account => true,
                // Source RecvPlayerGet: player owned by another account.
                Some(_) => anyhow::bail!("角色帐号不对应"),
                None => {
                    if world
                        .owners
                        .linked
                        .values()
                        .any(|active| active.account == account)
                    {
                        anyhow::bail!("您要登录的帐号已经在线");
                    }
                    false
                }
            }
        };
        if !waiting_for_same_owner {
            return Ok(());
        }
        if tokio::time::Instant::now() >= deadline {
            anyhow::bail!("角色已经在线");
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}


pub(super) fn lobby_result(reply: S2cMsg) -> AuthenticatedLobbyResult {
    AuthenticatedLobbyResult {
        replies: vec![reply],
        selected: None,
    }
}

pub(super) fn source_character_brief(player: &PlayerState) -> xlqy3_shared::models::CharBrief {
    xlqy3_shared::models::CharBrief {
        name: player.name.clone(),
        level: player.level,
        profession: player.profession,
        gender: player.gender,
        map: player.map.clone(),
        portrait: player.portrait,
    }
}

pub(super) fn source_character_creation_name_error(name: &str) -> Option<String> {
    // Intentional divergence: the source refused names on its abuse list or
    // outside its byte classes ("角色名称不合法"). The user removed that
    // check; only the GBK length limits remain.
    let (encoded, _, _) = encoding_rs::GBK.encode(name);
    if encoded.len() < 2 {
        return Some(xlqy3_shared::tr!("角色名称最少1个汉字或2个字母").into());
    }
    if encoded.len() > 16 {
        return Some(xlqy3_shared::tr!("角色名称最多8个汉字或16个字母").into());
    }
    // `db::build_source_character` still enforces the CP936 byte classes
    // (ASCII letters/digits, GB2312 hanzi). Refuse such names here with the
    // source lobby message instead of failing the whole create request.
    if !db::source_valid_character_name(name) {
        return Some(xlqy3_shared::tr!("角色名称不合法").into());
    }
    None
}

pub(super) async fn source_character_creation_online_error(
    world: &SharedWorld,
    account: &str,
    name: &str,
) -> Option<String> {
    world_job::on_world(world, |job_world| {
        source_character_creation_online_error_in(&mut *job_world, account, name)
    })
    .await
}

/// [`source_character_creation_online_error`] on the world itself (inside a world job).
pub(super) fn source_character_creation_online_error_in(
    world: &mut crate::world::World,
    account: &str,
    name: &str,
) -> Option<String> {
    let name_online = world
        .owners
        .linked
        .keys()
        .chain(world.owners.parked.keys())
        .any(|online_name| online_name.eq_ignore_ascii_case(name));
    if name_online {
        return Some(xlqy3_shared::tr!("角色已经在线").into());
    }
    let account_online = world.owners.account_online(account);
    account_online.then(|| xlqy3_shared::tr!("帐号已经在线").into())
}

pub(super) const SOURCE_NEWCOMER_SCRIPT_ID: &str = r"task\新人\新人出生.txt";
pub(super) const SOURCE_NEWCOMER_SCRIPT_VIRTUAL_PATH: &str = r"\Task\新人\新人出生.txt";
pub(super) const SOURCE_NEWCOMER_SCRIPT_SOURCE_PATH: &str = "Usr/GameServer/Task/新人/新人出生.txt";
pub(super) const SOURCE_NEWCOMER_SCRIPT_SHA256: &str =
    "c0b9b17957d3d36e280c964c6841a6178154f30d858cdb7222c68420804cd366";

pub(super) fn source_newcomer_item_names(player: &PlayerState) -> Result<&'static [&'static str; 12]> {
    let names = match (player.gender, player.profession) {
        (xlqy3_shared::models::Gender::Male, xlqy3_shared::models::Profession::Buddhist) => &[
            "尺素仙笺",
            "新手大礼包",
            "霜冥刃",
            "武圣战甲",
            "辟邪头盔",
            "鬼煞护腕",
            "赤壁回春",
            "狂战靴",
            "启缘钻戒",
            "启缘钻戒",
            "雷霆",
            "雪刃虎",
        ],
        (xlqy3_shared::models::Gender::Male, xlqy3_shared::models::Profession::Scholar) => &[
            "尺素仙笺",
            "新手大礼包",
            "炎钺杖",
            "沧海法衣",
            "金光冠",
            "霹雳护手",
            "赤壁回春",
            "魔舞之靴",
            "启缘钻戒",
            "启缘钻戒",
            "乱羽",
            "雪刃虎",
        ],
        (xlqy3_shared::models::Gender::Male, xlqy3_shared::models::Profession::Taoist) => &[
            "尺素仙笺",
            "新手大礼包",
            "斩龙剑",
            "玄武道衣",
            "麒麟道冠",
            "神机护腕",
            "赤壁回春",
            "智者之靴",
            "启缘钻戒",
            "启缘钻戒",
            "幻象",
            "雪刃虎",
        ],
        (xlqy3_shared::models::Gender::Female, xlqy3_shared::models::Profession::Buddhist) => &[
            "尺素仙笺",
            "新手大礼包",
            "祝融宝刀",
            "炎灵宝衣",
            "红玉金冠",
            "藏玉手镯",
            "吉祥项链",
            "追星踏影靴",
            "缘启钻戒",
            "缘启钻戒",
            "雷霆",
            "雪刃虎",
        ],
        (xlqy3_shared::models::Gender::Female, xlqy3_shared::models::Profession::Scholar) => &[
            "尺素仙笺",
            "新手大礼包",
            "寒戈杖",
            "澜沧法裙",
            "凤眼笄",
            "帝女手镯",
            "吉祥项链",
            "紫霞逐月靴",
            "缘启钻戒",
            "缘启钻戒",
            "乱羽",
            "雪刃虎",
        ],
        (xlqy3_shared::models::Gender::Female, xlqy3_shared::models::Profession::Taoist) => &[
            "尺素仙笺",
            "新手大礼包",
            "业火剑",
            "三霄法裙",
            "金蝶钗",
            "含香手镯",
            "吉祥项链",
            "莲花环绕靴",
            "缘启钻戒",
            "缘启钻戒",
            "幻象",
            "雪刃虎",
        ],
        (_, xlqy3_shared::models::Profession::None) => {
            anyhow::bail!("source newcomer onboarding has no profession")
        }
    };
    Ok(names)
}

pub(super) fn source_newcomer_skill_ids(player: &PlayerState) -> Result<&'static [&'static str]> {
    let ids: &[&str] = match player.profession {
        xlqy3_shared::models::Profession::Buddhist => &[
            "生活/剥取",
            xlqy3_shared::tr!("生活/捕捉"),
            xlqy3_shared::tr!("生活/采集"),
            xlqy3_shared::tr!("生活/挖矿"),
            xlqy3_shared::tr!("释家/武道/001"),
            xlqy3_shared::tr!("释家/禅宗/001"),
            xlqy3_shared::tr!("释家/禅宗/002"),
            xlqy3_shared::tr!("释家/密宗/001"),
        ],
        xlqy3_shared::models::Profession::Scholar => &[
            "生活/剥取",
            xlqy3_shared::tr!("生活/捕捉"),
            xlqy3_shared::tr!("生活/采集"),
            xlqy3_shared::tr!("生活/挖矿"),
            xlqy3_shared::tr!("儒家/火系/001"),
            xlqy3_shared::tr!("儒家/火系/003"),
            xlqy3_shared::tr!("儒家/电系/001"),
            xlqy3_shared::tr!("儒家/电系/002"),
            xlqy3_shared::tr!("儒家/电系/003"),
            xlqy3_shared::tr!("儒家/冰系/001"),
            xlqy3_shared::tr!("儒家/冰系/002"),
            xlqy3_shared::tr!("儒家/冰系/003"),
        ],
        xlqy3_shared::models::Profession::Taoist => &[
            "生活/剥取",
            xlqy3_shared::tr!("生活/捕捉"),
            xlqy3_shared::tr!("生活/采集"),
            xlqy3_shared::tr!("生活/挖矿"),
            xlqy3_shared::tr!("道家/咒术/001"),
            xlqy3_shared::tr!("道家/咒术/002"),
            xlqy3_shared::tr!("道家/符术/001"),
            xlqy3_shared::tr!("道家/符术/002"),
            xlqy3_shared::tr!("道家/剑术/001"),
            xlqy3_shared::tr!("道家/剑术/002"),
        ],
        xlqy3_shared::models::Profession::None => {
            anyhow::bail!("source newcomer onboarding has no profession")
        }
    };
    Ok(ids)
}

/// Execute the exact deployed newcomer server script at the one fresh-create
/// admission boundary used by the selected client. This is intentionally not
/// a reconnect/login hook: a level-one character may reconnect many times.
pub(super) fn apply_source_newcomer_onboarding(
    world: &crate::world::World,
    player: &mut PlayerState,
) -> Result<()> {
    anyhow::ensure!(
        player.level == 1
            && player.skills.is_empty()
            && player.inventory.bag.iter().all(Option::is_none)
            && player.inventory.equip.iter().all(Option::is_none),
        "source newcomer script requires pristine constructor state"
    );
    let before = player.clone();
    let ir = world
        .data
        .task_ir
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable during onboarding"))?;
    let script = ir
        .script(SOURCE_NEWCOMER_SCRIPT_ID)
        .ok_or_else(|| anyhow::anyhow!("selected source newcomer script is unavailable"))?;
    anyhow::ensure!(
        script.id == SOURCE_NEWCOMER_SCRIPT_ID
            && script.runtime == "server"
            && script.virtual_path == SOURCE_NEWCOMER_SCRIPT_VIRTUAL_PATH
            && script.entry_procedure == "Main"
            && script.source_vm_parse_status == "source-vm-parseable"
            && script.source_vm_first_invalid_line.is_none()
            && script.source.path == SOURCE_NEWCOMER_SCRIPT_SOURCE_PATH
            && script.source.sha256 == SOURCE_NEWCOMER_SCRIPT_SHA256
            && script.source.bytes == 4_045
            && script.source.encoding == "utf-8-sig"
            && !script.source.decode_replacement
            && script.operation_counts.get("host_call") == Some(&89),
        "selected source newcomer script metadata drifted"
    );

    let mut dialogue = crate::task_ir::TaskDialogueSession::new_detached_script(
        script,
        "new-character/onboarding".into(),
        player,
    )?;
    let advance = dialogue.start_with_runtime(
        player,
        &world.data.task_objectives,
        &world.data.items,
        &world.data.skills,
        ir,
    )?;
    anyhow::ensure!(
        advance.complete
            && advance.mutated
            && advance.effects.inventory_changed
            && advance.effects.skills_changed
            && advance.effects.attributes_changed,
        "selected source newcomer script did not complete both grant sets"
    );
    anyhow::ensure!(
        !advance.effects.gold_changed
            && !advance.effects.fame_changed
            && !advance.effects.honor_changed
            && !advance.effects.state_changed
            && !advance.effects.leveled_up
            && !advance.effects.travel_changed
            // AddSpcSkill's 「你学会了『%s』技能」 lines are the only
            // messages; they precede the first login and are not delivered.
            && advance.effects.system_messages.iter().all(|message| {
                player.skills.iter().any(|skill| {
                    *message == xlqy3_shared::tr!("你学会了『{}』技能", skill.name)
                })
            })
            && advance.effects.craft_results.is_empty()
            && advance.presentation_messages.is_empty()
            && advance.world_actions.is_empty()
            && advance.database_actions.is_empty(),
        "selected source newcomer script crossed its item/skill grant boundary"
    );
    anyhow::ensure!(
        matches!(
            advance.message,
            Some(S2cMsg::DialogueNode {
                kind: xlqy3_shared::models::DialogueNodeKind::End,
                ..
            })
        ),
        "selected source newcomer script yielded an interactive dialogue"
    );

    let expected_names = source_newcomer_item_names(player)?;
    let mut actual_names = player
        .inventory
        .bag
        .iter()
        .flatten()
        .map(|item| item.name.as_str())
        .collect::<Vec<_>>();
    let mut sorted_expected_names = expected_names.as_slice().to_vec();
    actual_names.sort_unstable();
    sorted_expected_names.sort_unstable();
    anyhow::ensure!(
        actual_names == sorted_expected_names,
        "selected source newcomer script granted the wrong item bundle"
    );
    for item in player.inventory.bag.iter().flatten() {
        anyhow::ensure!(
            item.quantity == 1 && item.bound && item.source_instance_id != 0,
            "selected source newcomer item '{}' lost its bound unit identity",
            item.name
        );
        match item.name.as_str() {
            "尺素仙笺" | "新手大礼包" => {}
            "雷霆" | "乱羽" | "幻象" => anyhow::ensure!(
                item.item_class == 3 && item.quality == 0 && item.appearance_flags == 0,
                "selected source newcomer effect item '{}' metadata drifted",
                item.name
            ),
            "雪刃虎" => anyhow::ensure!(
                item.item_class == 4 && item.quality == 4 && item.appearance_flags == 9_999_999,
                "selected source newcomer mount metadata drifted"
            ),
            // Source GiveTaskItem(name,4,1,7688479,1). The 满buff policy that
            // used to finalize these was removed (decision 22, 2026-11-19).
            _ => anyhow::ensure!(
                item.item_class == 4 && item.quality == 1 && item.appearance_flags == 7_688_479,
                "selected source newcomer equipment '{}' metadata drifted",
                item.name
            ),
        }
    }
    anyhow::ensure!(
        player.inventory.bag_traversal_order.len() == expected_names.len()
            && player.inventory.equip.iter().all(Option::is_none)
            && player.inventory.quick.iter().all(Option::is_none)
            && player.inventory.quick_traversal_order.is_empty()
            && player.inventory.craft.iter().all(Option::is_none)
            && player.inventory.cursor.is_none()
            && player.inventory.pending_pick_items.is_empty()
            && player.inventory.sale.iter().all(Option::is_none)
            && player.inventory.store.iter().all(Option::is_none)
            && player.inventory.trade.iter().all(Option::is_none),
        "selected source newcomer script mutated a non-bag item container"
    );

    let expected_skill_ids = source_newcomer_skill_ids(player)?;
    anyhow::ensure!(
        player
            .skills
            .iter()
            .map(|skill| skill.skill_id.as_str())
            .eq(expected_skill_ids.iter().copied())
            && player
                .skills
                .iter()
                .all(|skill| skill.level == 0 && skill.exp == 0 && skill.cooldown_ticks == 0),
        "selected source newcomer script granted the wrong skill bundle"
    );

    let mut after_without_grants = player.clone();
    after_without_grants.inventory = before.inventory.clone();
    after_without_grants.skills = before.skills.clone();
    anyhow::ensure!(
        serde_json::to_value(after_without_grants)? == serde_json::to_value(before)?,
        "selected source newcomer script changed non-grant character state"
    );
    Ok(())
}

/// Create one source character after authentication. Expected source
/// rejections remain typed lobby results; storage/catalogue failures are
/// returned to the transport as real errors.
pub(crate) async fn create_authenticated_character(
    world: &SharedWorld,
    storage_url: &str,
    account: &str,
    name: String,
    gender: u16,
    portrait: u16,
    profession: u16,
) -> Result<AuthenticatedLobbyResult> {
    if gender > 1 || portrait != 0 || profession > 2 {
        return Ok(lobby_result(S2cMsg::CreateCharResult {
            ok: false,
            reason: xlqy3_shared::tr!("角色创建数据不合法").into(),
            character: None,
        }));
    }
    let (name_error, has_source_map) = {
        let world = world.lease().await;
        (
            source_character_creation_name_error(&name),
            world.maps.contains_key(db::SOURCE_CREATION_MAP_ID),
        )
    };
    if let Some(reason) = name_error {
        return Ok(lobby_result(S2cMsg::CreateCharResult {
            ok: false,
            reason,
            character: None,
        }));
    }
    anyhow::ensure!(
        has_source_map,
        "selected source creation map '{}' is not loaded",
        db::SOURCE_CREATION_MAP_ID
    );
    if let Some(reason) = source_character_creation_online_error(world, account, &name).await {
        return Ok(lobby_result(S2cMsg::CreateCharResult {
            ok: false,
            reason,
            character: None,
        }));
    }

    let spawn_index = rand::thread_rng().gen_range(0..db::SOURCE_CREATION_SPAWNS.len()) as u8;
    let spec = db::SourceCharacterCreationSpec {
        name,
        source_gender: gender,
        source_portrait: portrait,
        source_profession: profession,
        spawn_index,
    };
    let prepared = {
        let world = world.lease().await;
        db::prepare_source_character_with_onboarding(&spec, |player| {
            new_character::onboard(&world, player)
        })?
    };
    let name = spec.name;
    let occupied = || {
        lobby_result(S2cMsg::CreateCharResult {
            ok: false,
            reason: xlqy3_shared::tr!("角色名称已经存在").into(),
            character: None,
        })
    };
    if !world.lease().await.character_names.reserve(&name) {
        return Ok(occupied());
    }
    // A rename that freed this name may still wait to be written.
    let creation = match world.saves_written().await {
        Ok(()) => {
            let (storage_url, account) = (storage_url.to_owned(), account.to_owned());
            crate::runtime::storage_blocking(move || {
                db::insert_prepared_source_character(&storage_url, &account, prepared)
            })
            .await
        }
        Err(error) => Err(error),
    };
    {
        let names = &mut world.lease().await.character_names;
        match &creation {
            Ok(db::SourceCharacterCreationOutcome::Created(_)) => names.created(&name),
            // Storage knows the name although the list did not: it stays taken.
            Ok(db::SourceCharacterCreationOutcome::RejectedNameOccupied) => {}
            Err(_) => names.release(&name),
        }
    }
    match creation? {
        db::SourceCharacterCreationOutcome::Created(loaded) => {
            let character = source_character_brief(&loaded.player);
            Ok(AuthenticatedLobbyResult {
                replies: vec![S2cMsg::CreateCharResult {
                    ok: true,
                    reason: String::new(),
                    character: Some(character),
                }],
                selected: Some(loaded),
            })
        }
        db::SourceCharacterCreationOutcome::RejectedNameOccupied => Ok(occupied()),
    }
}

/// 删除角色 in the lobby (source CharSelect.cpp:296-311, GameServer
/// GameMain.cpp:1575-1606, ChatMain.cpp:382-409). The account is already
/// authenticated and the client has confirmed the typed name, so no password
/// is checked again. The source skipped online characters; this also releases
/// one parked by the login that took over first and refuses, so no guild or marriage points at a missing member,
/// a character still in a guild or married (remake decision).
pub(crate) async fn delete_authenticated_character(
    world: &SharedWorld,
    storage_url: &str,
    account: &str,
    name: String,
) -> Result<S2cMsg> {
    let refused = |reason: &str| S2cMsg::DeleteCharResult {
        ok: false,
        reason: reason.into(),
        name: name.clone(),
    };
    if name.trim().is_empty() {
        return Ok(refused(xlqy3_shared::tr!("角色名不存在")));
    }
    if let Err(error) =
        wait_for_connected_selection_release(world, account, &name, SOURCE_RECONNECT_RELEASE_GRACE)
            .await
    {
        return Ok(refused(&error.to_string()));
    }
    release_detached_characters(world, account, "").await;
    if world_job::on_world(world, |job_world| {
        job_world.owners.parked.contains_key(&name)
    })
    .await
    {
        return Ok(refused(xlqy3_shared::tr!("角色已经在线")));
    }
    let Some(loaded) = load_player_record_blocking(world, storage_url, account, &name).await?
    else {
        return Ok(refused(xlqy3_shared::tr!("角色名不存在")));
    };
    if !loaded.player.guild_name.is_empty() {
        return Ok(refused(xlqy3_shared::tr!("请先退出帮派再删除角色")));
    }
    if loaded.player.married || !loaded.player.partner.is_empty() {
        return Ok(refused(xlqy3_shared::tr!("请先解除婚姻再删除角色")));
    }
    let deleted = {
        let (storage_url, account, name, revision) = (
            storage_url.to_owned(),
            account.to_owned(),
            name.clone(),
            loaded.revision,
        );
        crate::runtime::storage_blocking(move || {
            db::soft_delete_character(&storage_url, &account, &name, revision)
        })
        .await?
    };
    if matches!(deleted, db::CharacterDeleteOutcome::Deleted) {
        let mut world = world.lease().await;
        world.character_names.delete(&name);
        world.v3.forget_player(&name);
        crate::world::team_projection::member_is_deleted(&mut world, &name);
    }
    Ok(match deleted {
        db::CharacterDeleteOutcome::Deleted => S2cMsg::DeleteCharResult {
            ok: true,
            reason: String::new(),
            name,
        },
        db::CharacterDeleteOutcome::Missing => refused(xlqy3_shared::tr!("角色名不存在")),
        db::CharacterDeleteOutcome::Stale => {
            refused(xlqy3_shared::tr!("角色数据正在保存，请稍后再试"))
        }
    })
}

/// Process one message after LoginOk and before world admission. Selection is
/// strictly an owned-row lookup; only the explicit CreateChar path can insert.
/// `db::load_player_record` on the blocking thread pool, after the saves
/// queued so far: the character may just have left the world.
pub(super) async fn load_player_record_blocking(
    world: &SharedWorld,
    storage_url: &str,
    account: &str,
    name: &str,
) -> Result<Option<db::LoadedPlayer>> {
    world.saves_written().await?;
    let (storage_url, account, name) =
        (storage_url.to_owned(), account.to_owned(), name.to_owned());
    let loaded = crate::runtime::storage_blocking(move || {
        db::load_player_record(&storage_url, &account, &name)
    })
    .await?;
    if let Some(loaded) = &loaded {
        // Its creation may have been cut off before the list learned of it.
        let names = &mut world.lease().await.character_names;
        names.created(&loaded.player.name);
    }
    Ok(loaded)
}

pub(super) async fn answer_in_lobby(
    world: &SharedWorld,
    storage_url: &str,
    account: &str,
    message: xlqy3_shared::models::C2sMsg,
) -> Result<AuthenticatedLobbyResult> {
    use xlqy3_shared::models::C2sMsg;

    match message {
        C2sMsg::SelectChar { name } => {
            release_detached_characters(world, account, &name).await;
            if let Err(error) = wait_for_connected_selection_release(
                world,
                account,
                &name,
                SOURCE_RECONNECT_RELEASE_GRACE,
            )
            .await
            {
                return Ok(lobby_result(S2cMsg::SelectCharFail {
                    reason: error.to_string(),
                }));
            }
            // Load only after the previous connected owner has durably saved
            // and released its admission. Loading before the wait can revive a
            // stale pre-disconnect snapshot even when admission later succeeds.
            let Some(loaded) =
                load_player_record_blocking(world, storage_url, account, &name).await?
            else {
                return Ok(lobby_result(S2cMsg::SelectCharFail {
                    reason: xlqy3_shared::tr!("角色不存在或不属于此帐号").into(),
                }));
            };
            if let Err(error) = managed_character_selection_preview(world, account, &name).await {
                return Ok(lobby_result(S2cMsg::SelectCharFail {
                    reason: error.to_string(),
                }));
            }
            Ok(AuthenticatedLobbyResult {
                replies: Vec::new(),
                selected: Some(loaded),
            })
        }
        C2sMsg::CreateChar {
            name,
            gender,
            portrait,
            profession,
        } => {
            create_authenticated_character(
                world,
                storage_url,
                account,
                name,
                gender,
                portrait,
                profession,
            )
            .await
        }
        C2sMsg::DeleteChar { name } => {
            let reply = delete_authenticated_character(world, storage_url, account, name).await?;
            Ok(lobby_result(reply))
        }
        _ => Ok(AuthenticatedLobbyResult {
            replies: Vec::new(),
            selected: None,
        }),
    }
}

/// Outcome of one pre-lobby message (source `RecvLogin` + `LoginMain`).
pub(crate) enum LoginStep {
    /// Credentials accepted: enter the character lobby as this account,
    /// logged in from this kind of client.
    Authenticated {
        account: String,
        client_kind: xlqy3_shared::models::ClientKind,
        /// Display language of this session (never saved).
        locale: xlqy3_shared::i18n::Locale,
        /// Logged in with the password (not a resume token): the transport
        /// issues a fresh resume token for the automatic reconnect.
        issue_resume_token: bool,
    },
    /// Refused; send this `LoginFail` and keep waiting.
    Refused(S2cMsg),
    /// Refused because account and password do not match: what
    /// [`crate::login_guard`] counts.
    WrongPassword(S2cMsg),
    /// Not a login message.
    Ignored,
}

/// How long a reconnecting client may wait for its previous session of the
/// same account to finish saving before the login counts as a duplicate.
pub(super) const ACCOUNT_RELEASE_GRACE: Duration = Duration::from_secs(2);

/// Shared login/registration handling for every transport, matching the
/// source order: lowercase the account, reject an invalid name, reject an
/// account that is already online, then check the password (a new name is
/// created on first login).
pub(crate) async fn login_step(
    msg: xlqy3_shared::models::C2sMsg,
    world: &SharedWorld,
    storage_url: &str,
) -> Result<LoginStep> {
    use xlqy3_shared::models::C2sMsg;
    let refused = |reason: &str| {
        LoginStep::Refused(S2cMsg::LoginFail {
            reason: reason.into(),
        })
    };
    if let Some(refusal) = saves_gate::login_refusal(world, &msg) {
        return Ok(LoginStep::Refused(refusal));
    }
    if let C2sMsg::Resume {
        token,
        version,
        client_kind,
        locale,
    } = msg
    {
        return resume_step(&token, version, client_kind, locale, world, storage_url).await;
    }
    let (account, password, register, client_kind, requested_locale) = match msg {
        C2sMsg::Login {
            account,
            password,
            version,
            client_kind,
            locale,
        } => {
            // Source RecvLogin compares the client check code first.
            if version != xlqy3_shared::LOGIN_VERSION {
                tracing::info!(version, "login refused: outdated client");
                return Ok(refused(xlqy3_shared::tr!(
                    "客户端版本已经过期，请更新客户端"
                )));
            }
            (account, password, false, client_kind, locale)
        }
        // The registering client's kind only labels its presence; a
        // registration never takes over a live session.
        C2sMsg::Register {
            account,
            password,
            client_kind,
            locale,
            ..
        } => (account, password, true, client_kind, locale),
        _ => return Ok(LoginStep::Ignored),
    };
    // i18n: the session's display language. Absent (older clients) is
    // Chinese; a value this server does not know fails closed.
    let Some(locale) = requested_locale.resolve() else {
        tracing::info!(
            value = requested_locale.0,
            "login refused: unsupported locale"
        );
        return Ok(refused(xlqy3_shared::i18n::UNSUPPORTED_LOCALE));
    };
    let authenticated = |account: String| LoginStep::Authenticated {
        account,
        client_kind,
        locale,
        issue_resume_token: true,
    };
    let account = db::normalize_account(account.trim());
    if !db::valid_account_name(&account) {
        tracing::info!(account = %account, "login refused: invalid account name");
        return Ok(refused(xlqy3_shared::tr!("你要登录的帐号不合法")));
    }
    if !register && takeover::legacy_reconnect_guarded(world, &account, client_kind).await {
        tracing::info!(account = %account, "login refused: legacy reconnect after a takeover");
        return Ok(refused(xlqy3_shared::tr!("您要登录的帐号已经在线")));
    }
    let takes_over = !register;
    if !takes_over && account_online_after_grace(world, &account, ACCOUNT_RELEASE_GRACE).await {
        tracing::info!(account = %account, "login refused: account already online");
        return Ok(refused(xlqy3_shared::tr!("您要登录的帐号已经在线")));
    }
    let debug_simulation = world.lease().await.debug_simulation;
    if register {
        if !debug_simulation {
            return Ok(refused(xlqy3_shared::tr!(
                "请在登录界面的「注册账号」或官网注册"
            )));
        }
        let (s, a, p) = (storage_url.to_owned(), account.clone(), password.clone());
        let reg = crate::runtime::auth_blocking(move || db::register_account(&s, &a, &p)).await?;
        return Ok(match reg {
            Ok(()) => authenticated(account),
            Err(r) => refused(r.message()),
        });
    }
    let (s, a, p) = (storage_url.to_owned(), account.clone(), password.clone());
    if !debug_simulation {
        match crate::runtime::auth_blocking(move || db::verify_account_existing_only(&s, &a, &p))
            .await?
        {
            db::VerifyExistingOutcome::Authenticated { .. } => {}
            db::VerifyExistingOutcome::AccountNotFound => {
                return Ok(refused(xlqy3_shared::tr!(
                    "该账号尚未注册，请先注册账号"
                )));
            }
            db::VerifyExistingOutcome::WrongPassword => {
                return Ok(LoginStep::WrongPassword(S2cMsg::LoginFail {
                    reason: xlqy3_shared::tr!("你要登录的帐号密码有误").into(),
                }));
            }
        }
    } else if !crate::runtime::auth_blocking(move || db::verify_account(&s, &a, &p)).await? {
        return Ok(LoginStep::WrongPassword(S2cMsg::LoginFail {
            reason: xlqy3_shared::tr!("你要登录的帐号密码有误").into(),
        }));
    }
    // Only a verified login may replace a live session; it always gets the
    // account (a session that does not release is forced, see `takeover`).
    if takes_over {
        takeover::take_over_account(world, &account, takeover::TAKEOVER_RELEASE_GRACE).await;
    }
    Ok(authenticated(account))
}

/// Shown when a resume token no longer resumes (a newer password login of
/// the account, expiry, or a server-side revocation): log in again.
pub(crate) const RESUME_EXPIRED: &str = xlqy3_shared::tr!("登录已失效，请重新登录");

/// `C2sResume`: the automatic reconnect logs in again with its in-memory
/// token. Same version and locale checks as `Login`; a valid token takes the
/// account over like a verified password login.
pub(super) async fn resume_step(
    token: &str,
    version: u32,
    client_kind: xlqy3_shared::models::ClientKind,
    requested_locale: xlqy3_shared::i18n::RequestedLocale,
    world: &SharedWorld,
    storage_url: &str,
) -> Result<LoginStep> {
    let refused = |reason: &str| {
        LoginStep::Refused(S2cMsg::LoginFail {
            reason: reason.into(),
        })
    };
    if version != xlqy3_shared::LOGIN_VERSION {
        tracing::info!(version, "resume refused: outdated client");
        return Ok(refused(xlqy3_shared::tr!(
            "客户端版本已经过期，请更新客户端"
        )));
    }
    let Some(locale) = requested_locale.resolve() else {
        return Ok(refused(xlqy3_shared::i18n::UNSUPPORTED_LOCALE));
    };
    let resumed = {
        let (storage_url, token) = (storage_url.to_owned(), token.to_owned());
        tokio::task::spawn_blocking(move || db::resume_tokens::resume(&storage_url, &token))
            .await??
    };
    let Some(account) = resumed else {
        tracing::info!("resume refused: unknown or expired token");
        return Ok(refused(RESUME_EXPIRED));
    };
    tracing::info!(account = %account, "resumed after a dropped connection");
    takeover::take_over_account(world, &account, takeover::TAKEOVER_RELEASE_GRACE).await;
    Ok(LoginStep::Authenticated {
        account,
        client_kind,
        locale,
        issue_resume_token: false,
    })
}

/// Whether any character of `account` still has a live session.
pub(super) async fn account_online(world: &SharedWorld, account: &str) -> bool {
    world_job::on_world(world, |job_world| {
        account_online_in(&mut *job_world, account)
    })
    .await
}

/// [`account_online`] on the world itself (inside a world job).
pub(super) fn account_online_in(world: &mut crate::world::World, account: &str) -> bool {
    world
        .owners
        .linked
        .values()
        .any(|active| active.account == account)
}

pub(super) async fn account_online_after_grace(world: &SharedWorld, account: &str, grace: Duration) -> bool {
    let deadline = tokio::time::Instant::now() + grace;
    loop {
        if !account_online(world, account).await {
            return false;
        }
        if tokio::time::Instant::now() >= deadline {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

