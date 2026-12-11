//! Source `FadeOut()` / `FadeIn()` (blocking screen fades) on the native
//! Godot client: the same stepping as the Bevy client's
//! `client/src/screen_ui/fade.rs`, so a script that waits on a fade gets its
//! `ScreenFadeComplete` and continues (without it the server parks the script
//! and every later item use answers `script-running`).

#[derive(Clone, Debug)]
struct ActiveFade {
    capability: xlqy_wire::ScreenFade,
    level: u8,
    next_step_ms: u64,
}

#[derive(Default, Debug)]
pub struct ScreenFadeState {
    active: Option<ActiveFade>,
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

    /// Step the fade; returns `(interaction_id, fade_id)` once, when a fade
    /// that requires completion reaches its target.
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

    /// Overlay darkness 0.0..=1.0 (the Bevy client paints `level * 255 / 32`).
    pub fn alpha(&self) -> f32 {
        self.active
            .as_ref()
            .map_or(0.0, |active| f32::from(active.level) / 32.0)
    }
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

    fn fade(requires_completion: bool) -> xlqy_wire::ScreenFade {
        xlqy_wire::ScreenFade {
            interaction_id: "interaction".into(),
            fade_id: "fade".into(),
            sequence: "1".into(),
            from_level: 32,
            target_level: 0,
            step_ms: 40,
            first_step_immediate: true,
            requires_completion,
        }
    }

    #[test]
    fn a_blocking_fade_completes_exactly_once_at_its_target() {
        // Arrange
        let mut state = ScreenFadeState::default();
        state.begin(fade(true), 1_000);

        // Act
        let early = state.advance(1_000 + 40 * 30);
        let done = state.advance(1_000 + 40 * 31);
        let again = state.advance(1_000 + 40 * 40);

        // Assert
        assert_eq!(early, None);
        assert_eq!(done, Some(("interaction".into(), "fade".into())));
        assert_eq!(again, None);
    }

    #[test]
    fn a_non_blocking_fade_ends_without_a_completion() {
        // Arrange
        let mut state = ScreenFadeState::default();
        state.begin(fade(false), 0);

        // Act
        let done = state.advance(10_000);

        // Assert
        assert_eq!(done, None);
        assert_eq!(state.alpha(), 0.0);
    }
}
