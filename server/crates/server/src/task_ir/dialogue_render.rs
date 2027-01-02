use super::*;

impl TaskDialogueSession {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn resume_source_sleep_with_authoritative_world_runtime(
        &mut self,
        player: &mut PlayerState,
        objectives: &crate::task_objectives::TaskObjectiveCatalogue,
        items: &crate::items::ItemCatalogue,
        crafting: &crate::crafting::CraftingCatalogue,
        skills: &crate::skills::SkillCatalogue,
        ir: &TaskIrCatalogue,
        online_players: &crate::world::SourceConnectionSnapshot,
        maps: &HashMap<String, crate::world::MapInstance>,
        portals: &crate::teleport::SourcePortalCatalogue,
        passability: &crate::passability::PassabilityMap,
        drops: &mut crate::loot::SourceDropCatalogue,
        flowers: &crate::flowers::SourceFlowerCatalogue,
        rewards: &mut crate::death_scripts::SourceDeathScriptCatalogue,
    ) -> Result<DialogueAdvance> {
        self.resume_source_sleep_inner(
            player,
            TaskRuntime {
                objectives: Some(objectives),
                items: Some(items),
                crafting: Some(crafting),
                skills: Some(skills),
                ir: Some(ir),
                online_players: Some(online_players),
                maps: Some(maps),
                portals: Some(portals),
                passability: Some(passability),
                drops: Some(drops),
                flowers: Some(flowers),
                rewards: Some(rewards),
            },
            Instant::now(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn acknowledge_screen_fade_with_authoritative_world_runtime(
        &mut self,
        interaction_id: &str,
        fade_id: &str,
        player: &mut PlayerState,
        objectives: &crate::task_objectives::TaskObjectiveCatalogue,
        items: &crate::items::ItemCatalogue,
        crafting: &crate::crafting::CraftingCatalogue,
        skills: &crate::skills::SkillCatalogue,
        ir: &TaskIrCatalogue,
        online_players: &crate::world::SourceConnectionSnapshot,
        maps: &HashMap<String, crate::world::MapInstance>,
        portals: &crate::teleport::SourcePortalCatalogue,
        passability: &crate::passability::PassabilityMap,
        drops: &mut crate::loot::SourceDropCatalogue,
        flowers: &crate::flowers::SourceFlowerCatalogue,
        rewards: &mut crate::death_scripts::SourceDeathScriptCatalogue,
    ) -> Result<ScreenFadeCompletion> {
        self.acknowledge_screen_fade_inner(
            interaction_id,
            fade_id,
            player,
            TaskRuntime {
                objectives: Some(objectives),
                items: Some(items),
                crafting: Some(crafting),
                skills: Some(skills),
                ir: Some(ir),
                online_players: Some(online_players),
                maps: Some(maps),
                portals: Some(portals),
                passability: Some(passability),
                drops: Some(drops),
                flowers: Some(flowers),
                rewards: Some(rewards),
            },
            Instant::now(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn resume_screen_fade_with_authoritative_world_runtime(
        &mut self,
        player: &mut PlayerState,
        objectives: &crate::task_objectives::TaskObjectiveCatalogue,
        items: &crate::items::ItemCatalogue,
        crafting: &crate::crafting::CraftingCatalogue,
        skills: &crate::skills::SkillCatalogue,
        ir: &TaskIrCatalogue,
        online_players: &crate::world::SourceConnectionSnapshot,
        maps: &HashMap<String, crate::world::MapInstance>,
        portals: &crate::teleport::SourcePortalCatalogue,
        passability: &crate::passability::PassabilityMap,
        drops: &mut crate::loot::SourceDropCatalogue,
        flowers: &crate::flowers::SourceFlowerCatalogue,
        rewards: &mut crate::death_scripts::SourceDeathScriptCatalogue,
    ) -> Result<DialogueAdvance> {
        self.resume_screen_fade_inner(
            player,
            TaskRuntime {
                objectives: Some(objectives),
                items: Some(items),
                crafting: Some(crafting),
                skills: Some(skills),
                ir: Some(ir),
                online_players: Some(online_players),
                maps: Some(maps),
                portals: Some(portals),
                passability: Some(passability),
                drops: Some(drops),
                flowers: Some(flowers),
                rewards: Some(rewards),
            },
            Instant::now(),
        )
    }

    pub(super) fn acknowledge_screen_fade_inner(
        &mut self,
        interaction_id: &str,
        fade_id: &str,
        player: &mut PlayerState,
        runtime: TaskRuntime<'_>,
        now: Instant,
    ) -> Result<ScreenFadeCompletion> {
        if self
            .screen_fade
            .is_completed_capability(interaction_id, fade_id)
        {
            return Ok(ScreenFadeCompletion::Duplicate);
        }
        let pending = self
            .pending_screen_fade
            .as_ref()
            .ok_or_else(|| anyhow!("dialogue session has no pending screen fade"))?;
        anyhow::ensure!(
            interaction_id == self.interaction_id
                && interaction_id == pending.interaction_id
                && fade_id == pending.fade_id,
            "screen-fade completion capability mismatch"
        );
        let deadline = pending.deadline;
        self.pending_screen_fade
            .as_mut()
            .expect("validated pending screen fade")
            .acknowledged = true;
        if now < deadline {
            return Ok(ScreenFadeCompletion::Waiting);
        }
        self.finish_screen_fade(player, runtime, now)
            .map(ScreenFadeCompletion::Advanced)
    }

    pub(super) fn resume_screen_fade_inner(
        &mut self,
        player: &mut PlayerState,
        runtime: TaskRuntime<'_>,
        now: Instant,
    ) -> Result<DialogueAdvance> {
        let pending = self
            .pending_screen_fade
            .as_ref()
            .ok_or_else(|| anyhow!("dialogue session is not waiting for a screen fade"))?;
        anyhow::ensure!(
            pending.acknowledged,
            "screen-fade deadline cannot resume before client completion"
        );
        anyhow::ensure!(
            now >= pending.deadline,
            "screen-fade minimum deadline has not elapsed"
        );
        self.finish_screen_fade(player, runtime, now)
    }

    pub(super) fn finish_screen_fade(
        &mut self,
        player: &mut PlayerState,
        runtime: TaskRuntime<'_>,
        now: Instant,
    ) -> Result<DialogueAdvance> {
        let session_checkpoint = self.clone();
        let player_checkpoint = player.clone();
        let result = (|| {
            let pending = self
                .pending_screen_fade
                .take()
                .ok_or_else(|| anyhow!("dialogue session has no pending screen fade"))?;
            anyhow::ensure!(
                pending.acknowledged && now >= pending.deadline,
                "screen fade has not reached its authoritative continuation boundary"
            );
            self.screen_fade.set_level(pending.target_level);
            self.screen_fade
                .remember_completion(&pending.interaction_id, &pending.fade_id);
            self.next(player, runtime)
        })();
        match result {
            Ok(advance) => Ok(advance),
            Err(error) => {
                *self = session_checkpoint;
                *player = player_checkpoint;
                Err(error)
            }
        }
    }

    pub(super) fn next_screen_fade_sequence(&mut self) -> Result<u64> {
        self.screen_fade_sequence = self
            .screen_fade_sequence
            .checked_add(1)
            .ok_or_else(|| anyhow!("source screen-fade sequence exhausted"))?;
        Ok(self.screen_fade_sequence)
    }

    pub(super) fn blocking_screen_fade_message(pending: &PendingScreenFade) -> S2cMsg {
        S2cMsg::ScreenFade {
            interaction_id: pending.interaction_id.clone(),
            fade_id: pending.fade_id.clone(),
            sequence: pending.sequence.to_string(),
            from_level: pending.from_level,
            target_level: pending.target_level,
            step_ms: SOURCE_SCREEN_FADE_STEP_MS,
            first_step_immediate: true,
            requires_completion: true,
        }
    }

    pub(super) fn begin_blocking_screen_fade(
        &mut self,
        target_level: u8,
        source_line: u32,
        now: Instant,
    ) -> Result<Option<S2cMsg>> {
        anyhow::ensure!(
            target_level <= SOURCE_SCREEN_FADE_MAX_LEVEL,
            "source screen-fade target is outside 0..=32"
        );
        anyhow::ensure!(
            self.pending.is_none()
                && self.source_sleep_deadline.is_none()
                && self.pending_screen_fade.is_none(),
            "source screen fade overlaps another pending VM boundary"
        );
        let from_level = self.screen_fade.freeze(now);
        if from_level == target_level {
            return Ok(None);
        }
        let sequence = self.next_screen_fade_sequence()?;
        let fade_id = format!("{}:fade:{sequence}:line:{source_line}", self.interaction_id);
        let distance = u64::from(from_level.abs_diff(target_level));
        // The selected client mutates the first source brightness level in the
        // same activation that receives this capability. Only the remaining
        // levels are separated by the fixed 40 ms source cadence.
        let timed_steps = distance.saturating_sub(1);
        let pending = PendingScreenFade {
            interaction_id: self.interaction_id.clone(),
            fade_id,
            sequence,
            from_level,
            target_level,
            deadline: now
                + Duration::from_millis(
                    timed_steps.saturating_mul(u64::from(SOURCE_SCREEN_FADE_STEP_MS)),
                ),
            acknowledged: false,
        };
        let message = Self::blocking_screen_fade_message(&pending);
        self.pending_screen_fade = Some(pending);
        Ok(Some(message))
    }

    pub(super) fn finish_client_script_screen_fade(&mut self, now: Instant) -> Option<S2cMsg> {
        if !self.client_script_running {
            return None;
        }
        self.client_script_running = false;
        let from_level = self.screen_fade.freeze(now);
        if from_level >= SOURCE_SCREEN_FADE_MAX_LEVEL {
            return None;
        }
        let sequence = self
            .next_screen_fade_sequence()
            .expect("bounded task-session screen-fade sequence");
        let fade_id = format!("{}:fade:{sequence}:recovery", self.interaction_id);
        self.screen_fade.begin_recovery(now);
        Some(S2cMsg::ScreenFade {
            interaction_id: self.interaction_id.clone(),
            fade_id,
            sequence: sequence.to_string(),
            from_level,
            target_level: SOURCE_SCREEN_FADE_MAX_LEVEL,
            step_ms: SOURCE_SCREEN_FADE_STEP_MS,
            first_step_immediate: false,
            requires_completion: false,
        })
    }

    pub(super) fn resume_source_sleep_inner(
        &mut self,
        player: &mut PlayerState,
        runtime: TaskRuntime<'_>,
        now: Instant,
    ) -> Result<DialogueAdvance> {
        anyhow::ensure!(
            self.pending.is_none(),
            "source Sleep cannot overlap a browser dialogue node"
        );
        let deadline = self
            .source_sleep_deadline
            .ok_or_else(|| anyhow!("dialogue session is not waiting for source Sleep"))?;
        anyhow::ensure!(now >= deadline, "source Sleep deadline has not elapsed");
        let session_checkpoint = self.clone();
        let player_checkpoint = player.clone();
        self.source_sleep_deadline = None;
        match self.next(player, runtime) {
            Ok(advance) => Ok(advance),
            Err(error) => {
                *self = session_checkpoint;
                *player = player_checkpoint;
                Err(error)
            }
        }
    }

}

/// A selected-client `m_VarList` rebuilt from its text cells, with any newer
/// integer projection (connection packets) applied on top.
pub(super) fn client_variable_list(
    texts: &HashMap<String, String>,
    integers: &HashMap<String, i64>,
) -> SourceVarList {
    let mut list = SourceVarList::from_texts(texts.clone());
    for (name, value) in integers {
        if list.get(name) != Some(value) {
            list.insert(name.clone(), *value);
        }
    }
    list
}

pub(super) fn source_atoi_i64(text: Option<&String>) -> Option<i64> {
    text.map(|text| i64::from(source_atoi(text)))
}

pub(super) fn choice_table_message(
    interaction_id: &str,
    npc_id: &str,
    table: ChoiceTableYield,
    requires_response: bool,
) -> S2cMsg {
    S2cMsg::DialogueNode {
        interaction_id: interaction_id.to_string(),
        node_id: table.node_id,
        npc_id: npc_id.to_string(),
        kind: DialogueNodeKind::ChoiceTable,
        speaker: String::new(),
        portrait: String::new(),
        text: table.title,
        choices: table
            .rows
            .into_iter()
            .map(|row| DialogueChoice {
                id: row.id,
                label: row.columns[0].clone(),
                columns: row.columns.into_iter().collect(),
                source_ordinal: i32::try_from(row.source_ordinal)
                    .expect("source table ordinal fits i32"),
            })
            .collect(),
        input_max_bytes: 0,
        requires_response,
        allow_cancel: true,
        password_input: false,
        presentation: DialoguePresentation::default(),
    }
}

pub(super) fn normalized_source_virtual_path(path: &str) -> String {
    path.replace('\\', "/").trim_start_matches('/').to_string()
}

pub(super) static DIALOGUE_HEAD_PATHS: OnceLock<HashSet<String>> = OnceLock::new();

#[cfg(test)]
pub(super) fn load_test_dialogue_head_paths() -> HashSet<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data/tasks/scripts.fbs");
    let raw = std::fs::read(&path).expect("read scripts.fbs for dialogue head paths");
    fbs::decode_dialogue_head_paths(&raw).expect("decode dialogue head paths from scripts.fbs")
}

#[cfg(not(test))]
pub(super) fn load_test_dialogue_head_paths() -> HashSet<String> {
    HashSet::new()
}

pub(super) fn source_dialogue_head_paths() -> &'static HashSet<String> {
    DIALOGUE_HEAD_PATHS.get_or_init(load_test_dialogue_head_paths)
}

pub(super) fn source_dialogue_portrait_loaded(path: &str) -> bool {
    source_dialogue_head_paths().contains(&normalized_source_virtual_path(path).to_lowercase())
}

pub(crate) fn source_dialogue_presentation(
    kind: DialogueNodeKind,
    speaker: &str,
    portrait: &str,
    text: &str,
    player: &PlayerState,
) -> DialoguePresentation {
    if !matches!(kind, DialogueNodeKind::Line | DialogueNodeKind::Choice) {
        return DialoguePresentation::default();
    }

    let speaker_text = if speaker.starts_with("主角") {
        format!("{}：", player.name)
    } else {
        format!("{speaker}：")
    };
    let (portrait_kind, resolved_portrait, portrait_loaded) = if portrait.is_empty() {
        (DialoguePortraitKind::Absent, String::new(), false)
    } else if portrait.starts_with("主角") {
        let gender = match player.gender {
            Gender::Male => xlqy3_shared::tr!("男主角"),
            Gender::Female => xlqy3_shared::tr!("女主角"),
        };
        let resolved = xlqy3_shared::tr!("head/主角/{gender}/{:03}.img", player.portrait);
        let loaded = source_dialogue_portrait_loaded(&resolved);
        (DialoguePortraitKind::Protagonist, resolved, loaded)
    } else {
        let resolved = normalized_source_virtual_path(portrait);
        let loaded = source_dialogue_portrait_loaded(&resolved);
        (DialoguePortraitKind::Explicit, resolved, loaded)
    };
    let line_width = if portrait_loaded { 310 } else { 422 };
    let pages = if kind == DialogueNodeKind::Line {
        source_dialogue_pages(text, line_width)
    } else {
        Vec::new()
    };

    DialoguePresentation {
        portrait_kind,
        speaker_text,
        resolved_portrait,
        portrait_loaded,
        pages,
    }
}

pub(super) fn source_dialogue_pages(text: &str, line_width: u16) -> Vec<DialoguePage> {
    let (encoded, _, had_errors) = encoding_rs::GBK.encode(text);
    debug_assert!(!had_errors, "compiled source dialogue remains CP936");
    let bytes = encoded.as_ref();
    if bytes.is_empty() {
        return vec![DialoguePage {
            source_start: 0,
            source_end: 0,
            plain_text: String::new(),
            glyphs: Vec::new(),
        }];
    }
    let mut pages = Vec::new();
    let mut page_start = 0usize;

    while page_start < bytes.len() {
        let mut position = page_start;
        let mut x = 0u16;
        let mut line = 0u8;
        let mut color_rgb = 0x00ff_ffff;
        let mut plain_text = String::new();
        let mut glyphs = Vec::new();

        while position < bytes.len() {
            if bytes[position..].starts_with(b"<BR>") {
                position += 4;
                plain_text.push('\n');
                x = 0;
                line = line.saturating_add(1);
                if line >= 4 {
                    break;
                }
                continue;
            }
            if bytes[position..].starts_with(b"<color=") {
                if let Some((next, rgb)) = source_color_tag(bytes, position) {
                    position = next;
                    color_rgb = rgb;
                    continue;
                }
            }
            if bytes[position..].starts_with(b"</color>") {
                position += 8;
                color_rgb = 0x00ff_ffff;
                continue;
            }

            let source_offset = position;
            let byte = bytes[position];
            if (0xa1..=0xf7).contains(&byte)
                && position + 1 < bytes.len()
                && (0xa1..=0xfe).contains(&bytes[position + 1])
            {
                let low = bytes[position + 1];
                glyphs.push(DialogueGlyph {
                    source_offset: u16::try_from(source_offset)
                        .expect("source dialogue is capped at 499 bytes"),
                    x,
                    line,
                    advance: 12,
                    font_index: u16::from(byte - 0xa1) * 94 + u16::from(low - 0xa1),
                    color_rgb,
                });
                let (decoded, _) =
                    encoding_rs::GBK.decode_without_bom_handling(&bytes[position..position + 2]);
                plain_text.push_str(&decoded);
                position += 2;
                x += 12;
            } else if (32..=126).contains(&byte) {
                glyphs.push(DialogueGlyph {
                    source_offset: u16::try_from(source_offset)
                        .expect("source dialogue is capped at 499 bytes"),
                    x,
                    line,
                    advance: 6,
                    font_index: u16::from(byte) + 719,
                    color_rgb,
                });
                plain_text.push(char::from(byte));
                position += 1;
                x += 6;
            } else if byte < 32 {
                position += 1;
            } else {
                position = usize::min(position + 2, bytes.len());
                x += 12;
            }

            if x + 6 > line_width {
                x = 0;
                line = line.saturating_add(1);
                if line >= 4 {
                    break;
                }
            }
        }

        if position == page_start {
            break;
        }
        pages.push(DialoguePage {
            source_start: u16::try_from(page_start)
                .expect("source dialogue is capped at 499 bytes"),
            source_end: u16::try_from(position).expect("source dialogue is capped at 499 bytes"),
            plain_text,
            glyphs,
        });
        page_start = position;
    }
    pages
}

pub(super) fn source_color_tag(bytes: &[u8], start: usize) -> Option<(usize, u32)> {
    let mut position = start.checked_add(7)?;
    let mut channels = [0u8; 3];
    for (index, channel) in channels.iter_mut().enumerate() {
        let delimiter = if index == 2 { b'>' } else { b',' };
        let field_start = position;
        while position < bytes.len()
            && bytes[position] != b','
            && bytes[position] != b'>'
            && position - field_start <= 5
        {
            position += 1;
        }
        if position >= bytes.len() || bytes[position] != delimiter {
            return None;
        }
        let value = std::str::from_utf8(&bytes[field_start..position])
            .ok()?
            .parse::<i32>()
            .unwrap_or(0)
            .clamp(0, 255) as u8;
        *channel = value;
        position += 1;
    }
    Some((
        position,
        (u32::from(channels[0]) << 16) | (u32::from(channels[1]) << 8) | u32::from(channels[2]),
    ))
}

pub(super) fn task_item_slot(
    player: &PlayerState,
    container: ItemContainer,
    slot: u16,
) -> Result<&Option<ItemSlot>> {
    let slots = match container {
        ItemContainer::Bag => &player.inventory.bag,
        ItemContainer::Quick => &player.inventory.quick,
        _ => bail!("item script source container is not bag or quick"),
    };
    slots
        .get(usize::from(slot))
        .ok_or_else(|| anyhow!("item script source slot is outside the container"))
}

pub(super) fn task_item_slot_mut(
    player: &mut PlayerState,
    container: ItemContainer,
    slot: u16,
) -> Result<&mut Option<ItemSlot>> {
    let slots = match container {
        ItemContainer::Bag => &mut player.inventory.bag,
        ItemContainer::Quick => &mut player.inventory.quick,
        _ => bail!("item script source container is not bag or quick"),
    };
    slots
        .get_mut(usize::from(slot))
        .ok_or_else(|| anyhow!("item script source slot is outside the container"))
}

pub(super) fn same_task_item_identity(actual: &ItemSlot, expected: &ItemSlot) -> bool {
    let mut actual = actual.clone();
    actual.quantity = expected.quantity;
    actual == *expected
}

