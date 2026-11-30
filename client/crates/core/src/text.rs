//! Declarative text renderer (`render_text`) — a "command-line version" of the
//! whole screen — plus `parse_event`, the console/test command parser. Both read
//! the typed [`WorldSnapshot`]; no JSON.
use super::event::*;
use super::model::*;
use super::reduce::slot_occupant;
use super::world::WorldSnapshot;
use crate::AssistantTab;

// ───────────────────────── text renderer (declarative view) ─────────────────────────

/// Render the WHOLE current UI as READABLE TEXT — a debug view of the same state
/// the pixel UI draws. NOT a test judge (tests assert on ViewState).
pub fn render_text(model: &UiModel, w: &WorldSnapshot) -> String {
    let ch = &w.char;
    let mut s = String::new();
    s.push_str("══════ UI 状态 (文字版) ══════\n");
    match &model.carried {
        Some(c) => s.push_str(&format!(
            "🖐 光标: {} ×{}  (来自 {})\n",
            c.item.name,
            c.item.qty,
            c.source.name()
        )),
        None => s.push_str("🖐 光标: 空\n"),
    }
    if let Some(m) = &model.modal {
        s.push_str(&format!(
            "⧉ 模态: {}\n",
            match m {
                Modal::Dialogue => "对话".into(),
                Modal::Confirm { msg, .. } | Modal::Notice { msg, .. } => format!("确认「{msg}」"),
                Modal::Input { prompt, .. } => format!("输入「{prompt}」"),
                Modal::TradeGoldInput { prompt, .. } => format!("交易输入「{prompt}」"),
                Modal::CraftQuantityInput { prompt, .. } => {
                    format!("生活技能输入「{prompt}」")
                }
                Modal::StoreGoldInput { prompt, .. } => format!("仓库输入「{prompt}」"),
                Modal::ShopQuantityInput { prompt, .. } => format!("商店输入「{prompt}」"),
                Modal::VendingAdvertisementInput { prompt, .. }
                | Modal::VendingPriceInput { prompt, .. }
                | Modal::VendingQuantityInput { prompt, .. } => {
                    format!("摆摊输入「{prompt}」")
                }
            }
        ));
    }
    let open: Vec<WindowId> = model
        .z_order
        .iter()
        .copied()
        .filter(|id| model.is_open(*id))
        .collect();
    s.push_str(&format!(
        "窗口(z序): {}\n",
        if open.is_empty() {
            "无".into()
        } else {
            open.iter()
                .map(|w| w.title())
                .collect::<Vec<_>>()
                .join(" → ")
        }
    ));

    for id in open {
        s.push_str(&format!("\n┌──── {} ────\n", id.title()));
        match id {
            WindowId::Character => {
                let lv = if ch.title.is_empty() {
                    format!("Lv{}", ch.level)
                } else {
                    format!("Lv{}[{}]", ch.level, ch.title)
                };
                s.push_str(&format!("│ {} · {} · {}\n", ch.name, ch.prof, lv));
                s.push_str(&format!(
                    "│ 经验{}  元神{}  声望{}[PK:{}]  排名{}\n",
                    ch.exp, ch.numen, ch.fame, ch.honor, ch.rank
                ));
                let none = |v: &str| {
                    if v.is_empty() {
                        "无".to_string()
                    } else {
                        v.to_string()
                    }
                };
                s.push_str(&format!(
                    "│ 花名{}  配偶{}(好感{})  师徒{}\n",
                    none(&ch.rota),
                    none(&ch.partner),
                    ch.favor,
                    none(&ch.master)
                ));
                let al = &model.pending_alloc;
                let pa = |i: usize| {
                    if al[i] > 0 {
                        format!("(+{})", al[i])
                    } else {
                        String::new()
                    }
                };
                s.push_str(&format!(
                    "│ 力{}{} 敏{}{} 体{}{} 魂{}{}\n",
                    ch.str_,
                    pa(0),
                    ch.cel,
                    pa(1),
                    ch.body,
                    pa(2),
                    ch.soul,
                    pa(3)
                ));
                let staged: i32 = al.iter().sum();
                s.push_str(&format!(
                    "│ 潜能{}{}  命中{} 闪避{}\n",
                    ch.base_pts as i32 - staged,
                    if staged > 0 {
                        format!("(-{})", staged)
                    } else {
                        String::new()
                    },
                    ch.accuracy,
                    ch.dodge
                ));
                if staged > 0 {
                    s.push_str("│ [确定] [取消]  ← 加点未提交\n");
                }
                s.push_str(&format!(
                    "│ 气血 {}/{}  体力 {}/{}  法力 {}/{}\n",
                    ch.life[0], ch.life[1], ch.thew[0], ch.thew[1], ch.mana[0], ch.mana[1]
                ));
                s.push_str(&format!(
                    "│ 物攻防 {}/{}  法攻防 {}/{}\n",
                    ch.phys[0], ch.phys[1], ch.magic[0], ch.magic[1]
                ));
                s.push_str(&format!(
                    "│ 火{}/{} 电{}/{} 冰{}/{} 毒{}/{}\n",
                    ch.fire[0],
                    ch.fire[1],
                    ch.thunder[0],
                    ch.thunder[1],
                    ch.ice[0],
                    ch.ice[1],
                    ch.poison[0],
                    ch.poison[1]
                ));
            }
            WindowId::Inventory => {
                let held_from =
                    |slot: SlotRef| model.carried.as_ref().is_some_and(|c| c.source == slot);
                let eq = ["头", "身", "戒", "戒", "腕", "袍", "鞋", "武", "骑", "宠"];
                let slots: Vec<String> = (0..10)
                    .map(|i| match EquipSlot::from_idx(i as u32) {
                        Some(es) if held_from(SlotRef::Equip(es)) => {
                            format!("{}[空]", eq[i as usize])
                        }
                        _ => match w.equip.iter().find(|it| it.i == i) {
                            Some(it) => format!("{}[{}]", eq[i as usize], it.name),
                            None => format!("{}[空]", eq[i as usize]),
                        },
                    })
                    .collect();
                s.push_str(&format!("│ 装备: {}\n", slots.join(" ")));
                let page = model.win(WindowId::Inventory).map_or(0, |w| w.tab) as i64;
                let per = 40;
                s.push_str("│ 背包 (40 格):\n");
                for row in 0..5 {
                    let mut line = String::from("│  ");
                    for col in 0..8 {
                        let idx = page * per + row * 8 + col;
                        line.push_str(&match w.bag.iter().find(|it| it.i == idx) {
                            Some(_) if held_from(SlotRef::Bag(idx as u32)) => "[  ·  ]".into(),
                            Some(it) => format!(
                                "[{}{}]",
                                it.name.chars().take(3).collect::<String>(),
                                if it.qty > 1 {
                                    format!("×{}", it.qty)
                                } else {
                                    String::new()
                                }
                            ),
                            None => "[  ·  ]".into(),
                        });
                    }
                    s.push_str(&line);
                    s.push('\n');
                }
                s.push_str(&format!("│ 金 {}\n", ch.gold));
            }
            WindowId::Skill => {
                let page = model.win(WindowId::Skill).map_or(0, |w| w.tab) as i64;
                let tabs = ["系一", "系二", "系三", "生活"];
                let bar: Vec<String> = tabs
                    .iter()
                    .enumerate()
                    .map(|(i, t)| {
                        if i as i64 == page {
                            format!("[{t}]")
                        } else {
                            format!(" {t} ")
                        }
                    })
                    .collect();
                s.push_str(&format!("│ 页签: {}\n", bar.join("")));
                s.push_str(&format!(
                    "│ 战斗技能点 {}   生活技能点 {}\n",
                    ch.fight_pts, ch.live_pts
                ));
                for d in w.skill_defs.iter().filter(|d| d.page == page) {
                    let entry = w.skills.iter().find(|e| e.skill_id == d.skill_id);
                    let is_life = d.func == "live";
                    let level = entry.map_or(0, |e| e.level);
                    let tag = if entry.is_none() {
                        "⛔未学(灰)"
                    } else if is_life {
                        "🛠生活"
                    } else if d.func == "basic" {
                        "•被动"
                    } else if level == 0 {
                        "…待加点"
                    } else {
                        "✓可用"
                    };
                    s.push_str(&format!("│  {} Lv{}  {}\n", d.name, level, tag));
                }
            }
            WindowId::Task => {
                let sel = model.win(WindowId::Task).map_or(0, |w| w.selected);
                for (i, q) in w.quests.iter().enumerate() {
                    s.push_str(&format!(
                        "│ {} {} [{}]\n",
                        if i == sel { "▶" } else { " " },
                        q.title,
                        q.status
                    ));
                }
                if let Some(q) = w.quests.get(sel) {
                    s.push_str(&format!("│  ── {}\n", q.text));
                    for o in &q.objectives {
                        s.push_str(&format!(
                            "│    · {} {} {}/{}\n",
                            o.kind, o.target, o.progress, o.required
                        ));
                    }
                }
            }
            WindowId::TaskQuery => {
                let sel = model.win(WindowId::TaskQuery).map_or(0, |w| w.selected);
                s.push_str("│ NPC名称        任务名称          等级\n");
                if w.task_query.is_empty() {
                    s.push_str("│ (无查询数据)\n");
                }
                for (i, r) in w.task_query.iter().enumerate() {
                    s.push_str(&format!(
                        "│ {} {:<12} {:<14} {}{}\n",
                        if i == sel { "▶" } else { " " },
                        r.npc,
                        r.task,
                        r.level,
                        if r.taken { " (已接)" } else { "" }
                    ));
                }
                s.push_str("│ [自动寻找] → 寻路到选中 NPC\n");
            }
            _ => s.push_str("│ (该窗口尚未实现)\n"),
        }
    }
    s.push_str(&format!("\n聊天频道: {}\n", model.chat_channel.name()));
    s
}

/// Parse a console/test command string into a UiEvent (occupant/portrait resolved
/// from the typed world state). Forms: `toggle:Inventory` `slotclick:Bag:3`
/// `alloc:Str` `use:Bag:3` `upskill:<id>` `portrait:next` `channel:World` …
pub fn parse_event(s: &str, w: &WorldSnapshot) -> Option<UiEvent> {
    let mut it = s.split(':');
    let kind = it.next()?;
    Some(match kind {
        "toggle" => UiEvent::ToggleWindow(WindowId::parse(it.next()?)?),
        "open" => UiEvent::OpenWindow(WindowId::parse(it.next()?)?),
        "close" => UiEvent::CloseWindow(WindowId::parse(it.next()?)?),
        "cast" => UiEvent::Cast(it.next()?.to_string()),
        "cancel" => UiEvent::CancelCarry,
        "slotclick" => {
            let container = it.next()?;
            let idx: u32 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
            let slot = SlotRef::parse(container, idx)?;
            let occupant = slot_occupant(w, slot);
            UiEvent::SlotClicked { slot, occupant }
        }
        "use" => UiEvent::UseSlot(SlotRef::parse(
            it.next()?,
            it.next().and_then(|x| x.parse().ok()).unwrap_or(0),
        )?),
        "drop" => UiEvent::DropSlot(SlotRef::parse(
            it.next()?,
            it.next().and_then(|x| x.parse().ok()).unwrap_or(0),
        )?),
        "sortbag" => UiEvent::SortBag,
        // Source Exit.cpp popup buttons: exit:quit / exit:login / exit:trust / exit:system / exit:return.
        "exit" => UiEvent::ExitChoice(match it.next()? {
            "quit" => ExitChoice::Quit, "login" => ExitChoice::ReturnToLogin,
            "trust" => ExitChoice::OfflineTrust, "system" => ExitChoice::SystemOptions,
            "return" => ExitChoice::Return,
            _ => return None,
        }),
        "bagpage" => UiEvent::BagPage(it.next()?.parse().ok()?),
        "alloc" => UiEvent::AllocStat(match it.next()? {
            "Str" | "力" => Stat::Str,
            "Cel" | "敏" => Stat::Cel,
            "Body" | "体" => Stat::Body,
            "Soul" | "魂" => Stat::Soul,
            _ => return None,
        }),
        "confirmalloc" => UiEvent::ConfirmAlloc,
        "cancelalloc" => UiEvent::CancelAlloc,
        "portrait" => {
            let cur = w.char.portrait;
            let n = match it.next()? {
                "next" => (cur + 1).rem_euclid(51),
                "prev" => (cur - 1).rem_euclid(51),
                x => x.parse().ok()?,
            };
            UiEvent::SetPortrait(n)
        }
        "upskill" => UiEvent::UpgradeSkill(it.next()?.to_string()),
        "skillpage" => UiEvent::SkillPage(it.next()?.parse().ok()?),
        "craftop" => UiEvent::SelectCraftOperation(it.next()?.parse().ok()?),
        "craftrecipe" => UiEvent::SelectCraftRecipe(it.next()?.parse().ok()?),
        "craftscroll" => UiEvent::ScrollCraftList {
            list: match it.next()? {
                "0" | "operations" => CraftList::Operations,
                "1" | "recipes" => CraftList::Recipes,
                "2" | "requirements" => CraftList::Requirements,
                _ => return None,
            },
            line: it.next()?.parse().ok()?,
        },
        "craftstart" => UiEvent::StartCraft {
            action: it.next()?.parse().ok()?, items: it.next()?.parse().ok()?,
            recipe: it.collect::<Vec<_>>().join(":"),
        },
        "selecttask" => UiEvent::SelectTask(it.next()?.parse().ok()?),
        "task" => UiEvent::TaskAction(match it.next()? {
            "Reset" | "reset" => TaskAct::Reset,
            "Query" | "query" => TaskAct::Query,
            "Hint" | "hint" => TaskAct::Hint,
            _ => return None,
        }),
        "queryrow" => UiEvent::SelectQueryRow(it.next()?.parse().ok()?),
        "queryscroll" => UiEvent::ScrollTaskQuery(it.next()?.parse().ok()?),
        "autofind" => UiEvent::AutoFindTask,
        "nearrow" => UiEvent::SelectNearby(it.next()?.parse().ok()?),
        "social" => UiEvent::Social(match it.next()? {
            "Team" | "组队" => SocialAct::Team,
            "Trade" | "交易" => SocialAct::Trade,
            "Friend" | "好友" => SocialAct::Friend,
            "Follow" | "跟随" => SocialAct::Follow,
            "Profile" | "资料" => SocialAct::Profile,
            "Whisper" | "私聊" => SocialAct::Whisper,
            "Attributes" | "属性" => SocialAct::Attributes,
            "Equipment" | "装备" => SocialAct::Equipment,
            "Guild" | "帮派" => SocialAct::Guild,
            "Stall" | "摆摊" | "看摊" => SocialAct::Stall,
            _ => return None,
        }),
        "teamrow" => UiEvent::SelectTeamMember(it.next()?.parse().ok()?),
        "team" => UiEvent::TeamAction(match it.next()? {
            "New" | "新建" => TeamAct::New,
            "Kick" | "踢出" => TeamAct::Kick,
            "Transfer" | "移交" => TeamAct::Transfer,
            "Leave" | "离队" => TeamAct::Leave,
            "Invite" | "邀请" => TeamAct::Invite,
            "Attributes" | "属性" => TeamAct::InspectAttributes,
            "Coordinates" | "坐标" | "座标" => TeamAct::Locate,
            "Equipment" | "装备" => TeamAct::InspectEquipment,
            _ => return None,
        }),
        "teamexp" => UiEvent::TeamExpMode(match it.next()? {
            "0" | "Exclusive" | "独享" => TeamExpMode::Exclusive,
            "1" | "Shared" | "共享" => TeamExpMode::Shared,
            _ => return None,
        }),
        "teamitem" => UiEvent::TeamItemMode(match it.next()? {
            "0" | "Personal" | "个人" => TeamItemMode::Personal,
            "1" | "Free" | "自由" => TeamItemMode::Free,
            "2" | "RoundRobin" | "轮流" => TeamItemMode::RoundRobin,
            _ => return None,
        }),
        "friendrow" => UiEvent::SelectFriend(it.next()?.parse().ok()?),
        "friendinspect" => UiEvent::FriendInspect(it.next()?.parse().ok()?),
        "friendscroll" => UiEvent::FriendScroll(it.next()?.parse().ok()?),
        "seeuser" => UiEvent::OpenUserData,
        "friendtab" => UiEvent::FriendTab(FriendTab::from_idx(it.next()?.parse().ok()?)),
        "friendadd" => UiEvent::FriendAdd,
        "frienddel" => UiEvent::FriendDelete,
        "modalok" => UiEvent::ModalConfirm,
        "modalcancel" => UiEvent::ModalCancel,
        "modaldraft" => UiEvent::ModalDraftChanged(s.strip_prefix("modaldraft:")?.to_string()),
        "modalinput" => UiEvent::ModalInput(s.strip_prefix("modalinput:")?.to_string()),
        "dialoguecontinue" => UiEvent::DialogueContinue,
        "dialoguechoose" => UiEvent::DialogueChoose(it.next()?.parse().ok()?),
        "dialogueclose" => UiEvent::DialogueClose,
        "dialoguecancel" => UiEvent::DialogueCancel,
        "dialoguesubmit" => UiEvent::DialogueSubmit(s.strip_prefix("dialoguesubmit:")?.to_string()),
        "tradegoldinput" => UiEvent::TradeGoldInputRequested,
        "trade" => UiEvent::TradeAction(match it.next()? {
            "Lock" | "锁定" => TradeAct::Lock,
            "Unlock" | "解锁" => TradeAct::Unlock,
            "Confirm" | "交易" => TradeAct::Confirm,
            "Cancel" | "取消" => TradeAct::Cancel,
            _ => return None,
        }),
        "teaminvite" => UiEvent::TeamInvitationDecision {
            accept: match it.next()? {
                "accept" => true,
                "reject" => false,
                _ => return None,
            },
            leader: it.next()?.to_string(),
        },
        "teamapply" => UiEvent::TeamApplicationRequest {
            leader: it.next()?.to_string(),
        },
        "teamapplication" => UiEvent::TeamApplicationDecision {
            accept: match it.next()? {
                "accept" => true,
                "reject" => false,
                _ => return None,
            },
            applicant: it.next()?.to_string(),
        },
        "tradeinvite" => UiEvent::TradeInvitationDecision {
            accept: match it.next()? {
                "accept" => true,
                "reject" => false,
                _ => return None,
            },
            partner_name: it.next()?.to_string(),
        },
        "friendinvite" => UiEvent::FriendInvitationDecision {
            accept: match it.next()? {
                "accept" => true,
                "reject" => false,
                _ => return None,
            },
            requester: it.next()?.to_string(),
        },
        "guildrow" => UiEvent::SelectGuildMember(it.next()?.parse().ok()?),
        "guildnotice" => UiEvent::SelectGuildNotice(it.next()?.parse().ok()?),
        "guildinvite" => UiEvent::GuildInvitationDecision {
            accept: match it.next()? {
                "accept" => true,
                "reject" => false,
                _ => return None,
            },
            guild_name: it.next()?.to_string(),
        },
        "guildapplication" => UiEvent::GuildApplicationDecision {
            accept: match it.next()? {
                "accept" => true,
                "reject" => false,
                _ => return None,
            },
            applicant: it.next()?.to_string(),
        },
        "guild" => UiEvent::GuildAction(match it.next()? {
            "notice" => GuildAct::PublishNotice,
            "delnotice" => GuildAct::DeleteNotice,
            "rank" => GuildAct::AssignRank,
            "title" => GuildAct::AssignTitle,
            "kick" => GuildAct::KickMember,
            "leave" => GuildAct::Leave,
            "transfer" => GuildAct::TransferMaster,
            "donate" => GuildAct::Donate,
            _ => return None,
        }),
        "quickskill" => UiEvent::QuickSkill(it.next()?.parse().ok()?),
        "quickitem" => UiEvent::QuickItem(it.next()?.parse().ok()?),
        "channel" => UiEvent::ChatChannel(match it.next()? {
            "World" | "世界" => ChatChannel::World,
            "Map" | "本图" => ChatChannel::Map,
            "Near" | "附近" => ChatChannel::Near,
            "Team" | "组队" => ChatChannel::Team,
            "Guild" | "帮派" => ChatChannel::Guild,
            "Private" | "私聊" => ChatChannel::Private,
            _ => return None,
        }),
        "chattarget" => UiEvent::ChatTargetChanged(s.strip_prefix("chattarget:")?.to_string()),
        "chat" => UiEvent::ChatSubmit(s.strip_prefix("chat:")?.to_string()),
        "chatclear" => UiEvent::ChatClearRequested,
        "chatclearconfirm" => UiEvent::ChatClearConfirmed,
        "chatclearcancel" => UiEvent::ChatClearCancelled,
        "chatcolor" => UiEvent::ChatColorMenu,
        "chatcolorselect" => {
            UiEvent::ChatColorSelected(s.strip_prefix("chatcolorselect:")?.parse().ok()?)
        }
        "assistanttab" => UiEvent::AssistantTab(match it.next()? {
            "Basic" | "basic" | "基本设置" => AssistantTab::Basic,
            "Skills" | "skills" | "技能助手" => AssistantTab::Skills,
            "Items" | "items" | "物品助手" => AssistantTab::Items,
            "Protection" | "protection" | "保护助手" => AssistantTab::Protection,
            "Chat" | "chat" | "聊天助手" => AssistantTab::Chat,
            "Tasks" | "tasks" | "任务助手" => AssistantTab::Tasks,
            "Filters" | "filters" | "过滤助手" => AssistantTab::Filters,
            "Statistics" | "statistics" | "助手统计" => AssistantTab::Statistics,
            _ => return None,
        }),
        "autoplay" => UiEvent::Autoplay,
        "mount" => UiEvent::Mount,
        "rest" => UiEvent::Rest,
        "revive" => UiEvent::Revive,
        "interact" => UiEvent::Interact,
        _ => return None,
    })
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
