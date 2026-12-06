use bevy::prelude::*;
use bevy_egui::egui;

#[derive(Clone, Debug)]
struct ActiveFade {
    capability: xlqy_wire::ScreenFade,
    level: u8,
    next_step_ms: u64,
}

#[derive(Resource, Default, Debug)]
pub struct ScreenFadeState {
    active: Option<ActiveFade>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenFadeSnapshot {
    pub interaction_id: String,
    pub fade_id: String,
    pub sequence: String,
    pub level: u8,
    pub target_level: u8,
    pub step_ms: u16,
    pub requires_completion: bool,
}

impl ScreenFadeState {
    pub fn begin(&mut self, capability: xlqy_wire::ScreenFade, now_ms: u64) {
        let mut level = capability.from_level.min(32);
        let target = capability.target_level.min(32);
        if capability.first_step_immediate {
            level = step_towards(level, target);
        }
        self.active = Some(ActiveFade {
            next_step_ms: now_ms.saturating_add(u64::from(capability.step_ms.max(1))),
            capability,
            level,
        });
    }

    pub fn advance(&mut self, now_ms: u64) -> Option<(String, String)> {
        let active = self.active.as_mut()?;
        let target = active.capability.target_level.min(32);
        let step_ms = u64::from(active.capability.step_ms.max(1));
        while active.level != target && now_ms >= active.next_step_ms {
            active.level = step_towards(active.level, target);
            active.next_step_ms = active.next_step_ms.saturating_add(step_ms);
        }
        if active.level != target {
            return None;
        }
        let completion = active.capability.requires_completion.then(|| {
            (
                active.capability.interaction_id.clone(),
                active.capability.fade_id.clone(),
            )
        });
        self.active = None;
        completion
    }

    pub fn level(&self) -> u8 {
        self.active.as_ref().map_or(0, |active| active.level)
    }

    pub fn snapshot(&self) -> Option<ScreenFadeSnapshot> {
        let active = self.active.as_ref()?;
        Some(ScreenFadeSnapshot {
            interaction_id: active.capability.interaction_id.clone(),
            fade_id: active.capability.fade_id.clone(),
            sequence: active.capability.sequence.clone(),
            level: active.level,
            target_level: active.capability.target_level.min(32),
            step_ms: active.capability.step_ms.max(1),
            requires_completion: active.capability.requires_completion,
        })
    }

    pub fn paint(&self, context: &egui::Context, plane: super::root::SourcePlane) {
        let level = self.level();
        if level == 0 {
            return;
        }
        let alpha = u8::try_from(u16::from(level) * 255 / 32).unwrap_or(255);
        // Original `KmGame::Draw` runs `FadeScreen()` after world/weather and
        // before minimap, team list, HUD, and dialogue (`GameMain.cpp:331-344`).
        let target_rect = if crate::runtime_config::page_flags::is_mobile_hud() {
            context.viewport_rect()
        } else {
            plane.rect
        };
        context
            .layer_painter(egui::LayerId::new(
                Self::LAYER_ORDER,
                egui::Id::new("xlqy.screen.source-fade"),
            ))
            .rect_filled(target_rect, 0.0, egui::Color32::from_black_alpha(alpha));
    }

    pub(crate) const LAYER_ORDER: egui::Order = egui::Order::Background;
}

fn step_towards(level: u8, target: u8) -> u8 {
    match level.cmp(&target) {
        std::cmp::Ordering::Less => level.saturating_add(1),
        std::cmp::Ordering::Greater => level.saturating_sub(1),
        std::cmp::Ordering::Equal => level,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source_fade() -> xlqy_wire::ScreenFade {
        xlqy_wire::ScreenFade {
            interaction_id: "interaction".into(),
            fade_id: "fade".into(),
            sequence: "1".into(),
            from_level: 32,
            target_level: 0,
            step_ms: 40,
            first_step_immediate: true,
            requires_completion: true,
        }
    }

    #[test]
    fn source_fade_applies_first_step_immediately_and_completes_at_1240ms() {
        let mut state = ScreenFadeState::default();
        state.begin(source_fade(), 1_000);
        assert_eq!(state.level(), 31);
        assert_eq!(state.advance(2_239), None);
        assert_eq!(state.level(), 1);
        assert_eq!(
            state.advance(2_240),
            Some(("interaction".into(), "fade".into()))
        );
        assert_eq!(state.level(), 0);
    }

    #[test]
    fn screen_fade_renders_behind_hud_and_dialogue() {
        assert_eq!(ScreenFadeState::LAYER_ORDER, egui::Order::Background);
    }
}
