use xlqy_core::assistant::{chat, escape, medicine, meditation, protection::EfficiencyConfig};

#[derive(serde::Serialize)]
pub(in crate::game_render) struct EfficiencyConfigReport {
    pub(in crate::game_render::assistant_observation) enabled: bool,
    pub(in crate::game_render::assistant_observation) interval_seconds: i32,
}

/// Test-only browser observation for the source efficiency-protection fields.
pub(in crate::game_render) fn efficiency_config_report(
    config: &EfficiencyConfig,
) -> EfficiencyConfigReport {
    EfficiencyConfigReport {
        enabled: config.enabled,
        interval_seconds: config.interval_seconds,
    }
}

#[derive(serde::Serialize)]
pub(in crate::game_render) struct MedicineRuleReport<'a> {
    pub(in crate::game_render::assistant_observation) enabled: bool,
    pub(in crate::game_render::assistant_observation) threshold_percent: i32,
    pub(in crate::game_render::assistant_observation) interval_seconds: i32,
    pub(in crate::game_render::assistant_observation) item_name: &'a str,
}

#[derive(serde::Serialize)]
pub(in crate::game_render) struct MedicineConfigReport<'a> {
    pub(in crate::game_render::assistant_observation) enabled: bool,
    pub(in crate::game_render::assistant_observation) life: MedicineRuleReport<'a>,
    pub(in crate::game_render::assistant_observation) thew: MedicineRuleReport<'a>,
    pub(in crate::game_render::assistant_observation) mana: MedicineRuleReport<'a>,
    pub(in crate::game_render::assistant_observation) pet_life: MedicineRuleReport<'a>,
}

fn medicine_rule_report(rule: &medicine::Rule) -> MedicineRuleReport<'_> {
    MedicineRuleReport {
        enabled: rule.enabled,
        threshold_percent: rule.threshold_percent,
        interval_seconds: rule.interval_seconds,
        item_name: &rule.item_name,
    }
}

pub(in crate::game_render) fn medicine_config_report(
    config: &medicine::Config,
) -> MedicineConfigReport<'_> {
    MedicineConfigReport {
        enabled: config.enabled,
        life: medicine_rule_report(&config.life),
        thew: medicine_rule_report(&config.thew),
        mana: medicine_rule_report(&config.mana),
        pet_life: medicine_rule_report(&config.pet_life),
    }
}

#[derive(serde::Serialize)]
pub(in crate::game_render) struct MeditationRuleReport {
    pub(in crate::game_render::assistant_observation) enabled: bool,
    pub(in crate::game_render::assistant_observation) threshold_percent: i32,
}

#[derive(serde::Serialize)]
pub(in crate::game_render) struct MeditationConfigReport {
    pub(in crate::game_render::assistant_observation) enabled: bool,
    pub(in crate::game_render::assistant_observation) life: MeditationRuleReport,
    pub(in crate::game_render::assistant_observation) thew: MeditationRuleReport,
    pub(in crate::game_render::assistant_observation) mana: MeditationRuleReport,
    pub(in crate::game_render::assistant_observation) pet_life: MeditationRuleReport,
}

fn meditation_rule_report(rule: &meditation::Rule) -> MeditationRuleReport {
    MeditationRuleReport {
        enabled: rule.enabled,
        threshold_percent: rule.threshold_percent,
    }
}

pub(in crate::game_render) fn meditation_config_report(
    config: &meditation::Config,
) -> MeditationConfigReport {
    MeditationConfigReport {
        enabled: config.enabled,
        life: meditation_rule_report(&config.life),
        thew: meditation_rule_report(&config.thew),
        mana: meditation_rule_report(&config.mana),
        pet_life: meditation_rule_report(&config.pet_life),
    }
}

#[derive(serde::Serialize)]
pub(in crate::game_render) struct EscapeConfigReport {
    pub(in crate::game_render::assistant_observation) enabled: bool,
    pub(in crate::game_render::assistant_observation) green: bool,
    pub(in crate::game_render::assistant_observation) blue: bool,
    pub(in crate::game_render::assistant_observation) purple: bool,
    pub(in crate::game_render::assistant_observation) gold: bool,
}

pub(in crate::game_render) fn escape_config_report(config: &escape::Config) -> EscapeConfigReport {
    EscapeConfigReport {
        enabled: config.enabled,
        green: config.green,
        blue: config.blue,
        purple: config.purple,
        gold: config.gold,
    }
}

#[derive(serde::Serialize)]
pub(in crate::game_render) struct ChatConfigReport<'a> {
    pub(in crate::game_render::assistant_observation) enabled: bool,
    pub(in crate::game_render::assistant_observation) channel: u8,
    pub(in crate::game_render::assistant_observation) interval_seconds: u32,
    pub(in crate::game_render::assistant_observation) lines: &'a [String],
}

pub(in crate::game_render) fn chat_config_report(config: &chat::Config) -> ChatConfigReport<'_> {
    ChatConfigReport {
        enabled: config.enabled,
        channel: config.channel,
        interval_seconds: config.interval_seconds,
        lines: &config.lines,
    }
}

/// What the window shows as waiting for the server.
#[derive(serde::Serialize)]
pub(in crate::game_render) struct WaitReport {
    run: Option<&'static str>,
    saving: Option<&'static str>,
    veil: bool,
    line: Option<&'static str>,
}

pub(in crate::game_render) fn wait_report(notes: &xlqy_app::AssistantNotes) -> WaitReport {
    WaitReport {
        run: notes.run.map(|note| note.text),
        saving: notes.saving.map(|note| note.text),
        veil: notes.veil().is_some(),
        line: notes.line().map(|note| note.text),
    }
}
