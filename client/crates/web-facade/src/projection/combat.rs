//! The touch HUD's combat projection (facade API v2): the hero's display
//! position, F1..F10 with live cooldowns, costs and the local cast verdict,
//! the locked target, a queued cast, and the typed notices.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;
use xlqy_movement::cast::learned_level;

use crate::game::{MotionOwner, NoticeKind, QUICK_SLOTS};
use crate::WebClient;

/// One quick-bar slot (source `m_QuickSkill[slot]`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct QuickSlotView {
    /// 0 = F1.
    pub slot: u8,
    /// Empty when unbound.
    pub skill_id: String,
    pub name: String,
    /// Remaining cooldown, counted down locally between server pushes.
    pub cooldown_ms: u32,
    /// The learned level's full interval, for the cooldown ring.
    pub cooldown_total_ms: u32,
    pub mana_cost: i32,
    pub thew_cost: i32,
    pub life_cost: i32,
    pub dander_cost: i32,
    /// 攻击/降低/捕捉 (the 攻击 button may pick it).
    pub offensive: bool,
    /// Empty when a press would cast now, else the refusal kind
    /// (`cooldown`, `insufficient-resources`, …).
    pub refusal: String,
}

/// One typed refusal or failure line (newest last).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct HeroNoticeView {
    pub seq: u32,
    pub kind: NoticeKind,
    pub reason: String,
    pub text: String,
}

/// One visible actor or object, for tap picking and the target pill
/// (drawing data arrives with the M2 frame buffer).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct ActorView {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub hp: i32,
    pub hp_max: i32,
    /// What a tap does (`attack`, `talk`, `pickup`; empty: nothing).
    pub tap: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct CombatView {
    /// The hero's sub-tick display position (world px).
    pub x: f32,
    pub y: f32,
    /// Source direction code 0..7.
    pub direction: u8,
    pub moving: bool,
    /// Touch input owns the hero (else the 前往 navigator).
    pub touch_owned: bool,
    pub locked_target: String,
    /// A pressed skill waiting for the stop/dismount (empty when none).
    pub queued_skill: String,
    /// 攻击 is fighting its target on its own (the auto attack).
    pub auto_attack: bool,
    pub slots: Vec<QuickSlotView>,
    pub notices: Vec<HeroNoticeView>,
    pub actors: Vec<ActorView>,
}

fn slot_view(client: &WebClient, slot: usize) -> QuickSlotView {
    let mut view = QuickSlotView {
        slot: slot as u8,
        ..Default::default()
    };
    let Some(world) = client.world() else {
        return view;
    };
    let skill_id = world.quick_skill_ids[slot].as_str();
    if skill_id.is_empty() {
        return view;
    }
    let hero = client.game().hero();
    let now_ms = client.now_ms;
    view.skill_id = skill_id.to_owned();
    view.name = world
        .skills
        .iter()
        .find(|skill| skill.skill_id == skill_id)
        .map(|skill| skill.name.clone())
        .unwrap_or_default();
    view.cooldown_ms =
        u32::try_from(hero.clock().remaining_ms(skill_id, now_ms)).unwrap_or(u32::MAX);
    if let Some(level) = learned_level(world, skill_id) {
        view.cooldown_total_ms = u32::from(level.cooldown) * 1_000;
        view.mana_cost = level.mana as i32;
        view.thew_cost = level.thew as i32;
        view.life_cost = level.life as i32;
        view.dander_cost = level.dander as i32;
    }
    view.offensive = world
        .skill_defs
        .iter()
        .find(|definition| definition.skill_id == skill_id)
        .is_some_and(|definition| definition.automation.function.is_offensive());
    let verdict = client.press_verdict(skill_id);
    view.refusal = verdict
        .err()
        .map(|refusal| refusal.kind().to_owned())
        .unwrap_or_default();
    view
}

/// The combat HUD of the in-world hero; `None` outside the world.
pub fn project_combat(client: &WebClient) -> Option<CombatView> {
    let world = client.world()?;
    let clamp = |value: i64| value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    let actors = world
        .entities
        .iter()
        .map(|entity| ActorView {
            id: entity.id.clone(),
            kind: entity.kind.clone(),
            name: entity.name.clone(),
            x: clamp(entity.x),
            y: clamp(entity.y),
            hp: clamp(entity.hp),
            hp_max: clamp(entity.hp_max),
            tap: crate::game::tap_action(entity)
                .unwrap_or_default()
                .to_owned(),
        })
        .collect();
    let hero = client.game().hero();
    let walker = hero.walker();
    let shown = walker.display_pos();
    Some(CombatView {
        x: shown.x,
        y: shown.y,
        direction: xlqy_movement::facing_direction(walker.facing),
        moving: walker.moving,
        touch_owned: hero.owner() == MotionOwner::Hero,
        locked_target: hero.locked_target().unwrap_or_default().to_owned(),
        queued_skill: hero
            .intent()
            .map(|intent| intent.skill_id.clone())
            .unwrap_or_default(),
        auto_attack: client.auto_attacking(),
        slots: (0..QUICK_SLOTS)
            .map(|slot| slot_view(client, slot))
            .collect(),
        notices: hero
            .notices()
            .map(|notice| HeroNoticeView {
                seq: notice.seq,
                kind: notice.kind,
                reason: notice.reason.clone(),
                text: notice.text.clone(),
            })
            .collect(),
        actors,
    })
}
