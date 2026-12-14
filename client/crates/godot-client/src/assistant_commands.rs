//! 仙侣助手 settings sent by the touch panel (`AssistantSheet.gd`).
//!
//! One verb, `assistant_set`, writes one setting to an absolute value, so a
//! repeated or delayed command never flips a switch the wrong way. The panel
//! has no 应用设置 button: [`AutoSave`] applies the draft shortly after the last
//! edit, and holds back edits made while a save is in flight (the shared editor
//! is locked then and would drop them).

use super::mobile_commands_impl::MobileCmd;
use crate::ui;
use xlqy_core::assistant::{
    basic, chat, filters, medicine, protection, AssistantQuickSlot, AssistantSkillEdit,
};

/// Quiet time after the last edit before the draft is saved.
const SAVE_DELAY_MS: u64 = 600;

/// What the panel currently shows for settings that only have a toggle event.
pub struct Shown {
    pub show_life: bool,
}

fn activity(key: &str) -> Option<u8> {
    Some(match key {
        "pickup" => 0,
        "skin" => 1,
        "gather" => 2,
        "mine" => 3,
        "combat" => 4,
        _ => return None,
    })
}

fn filter_kind(key: &str) -> Option<filters::Kind> {
    activity(key).and_then(filters::Kind::from_activity)
}

fn medicine_resource(key: &str) -> Option<medicine::Resource> {
    Some(match key {
        "life" => medicine::Resource::Life,
        "thew" => medicine::Resource::Thew,
        "mana" => medicine::Resource::Mana,
        "pet" => medicine::Resource::PetLife,
        _ => return None,
    })
}

fn protection_resource(key: &str) -> Option<protection::Resource> {
    Some(match key {
        "life" => protection::Resource::Life,
        "thew" => protection::Resource::Thew,
        "mana" => protection::Resource::Mana,
        "pet" => protection::Resource::PetLife,
        _ => return None,
    })
}

fn escape_color(key: &str) -> Option<protection::Color> {
    Some(match key {
        "green" => protection::Color::Green,
        "blue" => protection::Color::Blue,
        "purple" => protection::Color::Purple,
        "gold" => protection::Color::Gold,
        _ => return None,
    })
}

fn skill_edit(group: &str, index: &str, field: &str, value: i32) -> Option<AssistantSkillEdit> {
    let support = match group {
        "attack" => false,
        "support" => true,
        _ => return None,
    };
    let index: usize = index.parse().ok()?;
    if index >= if support { 4 } else { 6 } {
        return None;
    }
    Some(match field {
        "enabled" => AssistantSkillEdit::Enabled {
            support,
            index,
            enabled: value != 0,
        },
        "interval" => AssistantSkillEdit::Interval {
            support,
            index,
            seconds: value.clamp(1, 3_600) as u32,
        },
        "key" => AssistantSkillEdit::Select {
            support,
            index,
            key: u8::try_from(value)
                .ok()
                .and_then(AssistantQuickSlot::from_index)?,
        },
        _ => return None,
    })
}

/// Typed names or sentences: one per line, trimmed, no blanks or repeats.
/// The server stores GBK and refuses the whole configuration for one emoji,
/// which a phone keyboard offers on every page, so emoji are dropped here.
fn clean_lines(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for line in text.split(['\n', '\r']) {
        let line: String = line
            .chars()
            .filter(|c| *c as u32 <= 0xFFFF && !c.is_control())
            .filter(|c| !matches!(*c, '\u{200D}' | '\u{FE0E}' | '\u{FE0F}'))
            .collect();
        let line = line.trim().to_owned();
        if !line.is_empty() && !out.contains(&line) {
            out.push(line);
        }
    }
    out.join("\n")
}

/// The edit behind one `assistant_set <path>[=<text>]` command; `None` for an
/// unknown setting.
pub fn set_event(path: &str, value: i32, shown: &Shown) -> Option<Vec<ui::UiEvent>> {
    let (path, text) = path.split_once('=').unwrap_or((path, ""));
    let parts: Vec<&str> = path.split('.').collect();
    let on = value != 0;
    let percent = value.clamp(1, 100);
    let event = match parts.as_slice() {
        ["activity", key] => ui::UiEvent::AssistantActivityEnabled {
            kind: activity(key)?,
            enabled: on,
        },
        ["basic", key] => ui::UiEvent::AssistantBasic(match *key {
            "team" => basic::Edit::AutoTeam(on),
            "repair" => basic::Edit::AutoRepair(on),
            "identify" => basic::Edit::AutoIdentify(on),
            "package" => basic::Edit::AutoOpenPackage(on),
            "capture" => basic::Edit::AutoCapture(on),
            _ => return None,
        }),
        ["show_life"] => {
            if shown.show_life == on {
                return Some(Vec::new());
            }
            ui::UiEvent::AssistantSetting(ui::AssistantSetting::ShowLife)
        }
        ["mount"] => ui::UiEvent::AssistantProtection(protection::Edit::AutoMount(on)),
        ["efficiency", "enabled"] => {
            ui::UiEvent::AssistantProtection(protection::Edit::EfficiencyEnabled(on))
        }
        ["efficiency", "interval"] => ui::UiEvent::AssistantProtection(
            protection::Edit::EfficiencyInterval(value.clamp(5, 3_600)),
        ),
        ["medicine", "enabled"] => ui::UiEvent::AssistantMedicine(medicine::Edit::Master(on)),
        ["medicine", res, field] => {
            let res = medicine_resource(res)?;
            ui::UiEvent::AssistantMedicine(match *field {
                "enabled" => medicine::Edit::Enabled(res, on),
                "threshold" => medicine::Edit::Threshold(res, percent),
                "interval" => medicine::Edit::Interval(res, value.clamp(1, 3_600)),
                "item" => medicine::Edit::ItemName(res, text.trim().to_owned()),
                _ => return None,
            })
        }
        ["meditation", "enabled"] => {
            ui::UiEvent::AssistantProtection(protection::Edit::MeditationMaster(on))
        }
        ["meditation", res, field] => {
            let res = protection_resource(res)?;
            ui::UiEvent::AssistantProtection(match *field {
                "enabled" => protection::Edit::MeditationEnabled(res, on),
                "threshold" => protection::Edit::MeditationThreshold(res, percent),
                _ => return None,
            })
        }
        ["escape", "enabled"] => {
            ui::UiEvent::AssistantProtection(protection::Edit::EscapeMaster(on))
        }
        ["escape", color] => ui::UiEvent::AssistantProtection(protection::Edit::EscapeColor(
            escape_color(color)?,
            on,
        )),
        ["skill", group, index, field] => {
            ui::UiEvent::AssistantSkill(skill_edit(group, index, field, value)?)
        }
        ["filter", "legacy", key] => {
            ui::UiEvent::AssistantFilters(filters::Command::DiscardLegacy {
                activity: activity(key)?,
            })
        }
        ["filter", "grade", grade] => ui::UiEvent::AssistantFilters(filters::Command::Edit(
            filters::Edit::AttackGrade(grade.parse().ok()?, on),
        )),
        ["filter", key, "enabled"] => ui::UiEvent::AssistantFilters(filters::Command::Edit(
            filters::Edit::Enabled(filter_kind(key)?, on),
        )),
        ["filter", key, "lines"] => ui::UiEvent::AssistantFilters(filters::Command::Edit(
            filters::Edit::Lines(filter_kind(key)?, clean_lines(text)),
        )),
        ["chat", field] => ui::UiEvent::AssistantChat(match *field {
            "enabled" => chat::Edit::Enabled(on),
            "channel" => chat::Edit::Channel(u8::try_from(value).ok()?),
            "interval" => chat::Edit::Interval(value.clamp(1, 3_600) as u32),
            "lines" => chat::Edit::Lines(clean_lines(text)),
            _ => return None,
        }),
        _ => return None,
    };
    Some(vec![event])
}

/// Saves the draft after the last edit instead of waiting for a button.
#[derive(Default)]
pub struct AutoSave {
    due_ms: Option<u64>,
    held: Vec<MobileCmd>,
}

impl AutoSave {
    /// Keeps `cmd` for later when a save is in flight.
    pub fn hold_if_saving(&mut self, cmd: &MobileCmd, saving: bool) -> bool {
        if saving {
            self.held.push(cmd.clone());
        }
        saving
    }

    /// Edits held during the last save, once it has been answered. After a
    /// conflict they belong to a draft that is gone.
    pub fn release(&mut self, saving: bool, conflict: bool) -> Vec<MobileCmd> {
        if saving {
            return Vec::new();
        }
        let held = std::mem::take(&mut self.held);
        if conflict {
            return Vec::new();
        }
        held
    }

    pub fn edited(&mut self, now_ms: u64) {
        self.due_ms = Some(now_ms + SAVE_DELAY_MS);
    }

    /// True once, when the draft should be saved now.
    pub fn take_due(&mut self, now_ms: u64, saving: bool) -> bool {
        if saving || self.due_ms.is_none_or(|due| now_ms < due) {
            return false;
        }
        self.due_ms = None;
        true
    }

    /// True when unsaved edits must be saved now, before the run starts.
    pub fn take_now(&mut self, saving: bool) -> bool {
        !saving && self.due_ms.take().is_some()
    }

    /// The draft was saved, replaced or left with the session.
    pub fn cancel(&mut self) {
        self.due_ms = None;
    }
}

/// Names the filters can use right now: what stands around the hero. The
/// server compares whole names, so picking one beats typing it.
pub fn nearby_names(world: &ui::WorldSnapshot, kind: filters::Kind) -> Vec<String> {
    use xlqy_core::assistant::filters::Kind;
    let mut names: Vec<String> = Vec::new();
    for e in &world.entities {
        let wanted = match kind {
            Kind::Combat => {
                e.kind == "enemy"
                    && e.owner_name.is_empty()
                    && matches!(
                        e.interaction,
                        ui::EntityInteraction::PassiveAttack | ui::EntityInteraction::ActiveAttack
                    )
            }
            Kind::Gather => e.interaction == ui::EntityInteraction::Gather,
            Kind::Mine => e.interaction == ui::EntityInteraction::Dig,
            Kind::Pickup => e.kind == "item",
        };
        if wanted && !e.name.is_empty() && !names.contains(&e.name) {
            names.push(e.name.clone());
        }
    }
    names.sort();
    names.truncate(12);
    names
}

#[cfg(test)]
#[path = "assistant_commands_tests.rs"]
mod tests;
