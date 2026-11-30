use xlqy_app::SourceArchetype;

pub const SOURCE_TICK_MS: u64 = 40;
const STANDING_FRAME_MS: u64 = SOURCE_TICK_MS * 4;
const ACTION_FRAME_MS: u64 = SOURCE_TICK_MS * 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeroPhase {
    Standing,
    Action,
}

impl HeroPhase {
    pub const fn asset_key(self) -> &'static str {
        match self {
            Self::Standing => "standing",
            Self::Action => "action",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeroFrame {
    pub phase: HeroPhase,
    pub index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterCreateAnimation {
    archetype: SourceArchetype,
    screen_started_ms: u64,
    standing_started_ms: u64,
    action_pending: bool,
    action_started_ms: Option<u64>,
}

impl CharacterCreateAnimation {
    pub const fn new(archetype: SourceArchetype, now_ms: u64) -> Self {
        Self {
            archetype,
            screen_started_ms: now_ms,
            standing_started_ms: now_ms,
            action_pending: false,
            action_started_ms: None,
        }
    }

    pub fn play_action(&mut self, archetype: SourceArchetype, now_ms: u64) {
        self.archetype = archetype;
        self.action_pending = false;
        self.action_started_ms = Some(now_ms);
    }

    pub fn prepare_action(&mut self, archetype: SourceArchetype) {
        self.archetype = archetype;
        self.action_pending = true;
        self.action_started_ms = None;
    }

    pub const fn action_is_pending(self) -> bool {
        self.action_pending
    }

    pub fn start_pending_action(&mut self, now_ms: u64) -> Option<SourceArchetype> {
        if self.action_pending {
            let archetype = self.archetype;
            self.play_action(self.archetype, now_ms);
            return Some(archetype);
        }
        None
    }

    pub fn synchronize_archetype(&mut self, archetype: SourceArchetype) {
        if self.archetype != archetype {
            self.prepare_action(archetype);
        }
    }

    pub fn hero_frame(&mut self, now_ms: u64) -> HeroFrame {
        if let Some(started_ms) = self.action_started_ms {
            let index = now_ms.saturating_sub(started_ms) as usize / ACTION_FRAME_MS as usize;
            if index < action_frame_count(self.archetype) {
                return HeroFrame {
                    phase: HeroPhase::Action,
                    index,
                };
            }
            self.action_started_ms = None;
            self.standing_started_ms =
                started_ms + action_frame_count(self.archetype) as u64 * ACTION_FRAME_MS;
        }
        HeroFrame {
            phase: HeroPhase::Standing,
            index: (now_ms.saturating_sub(self.standing_started_ms) as usize
                / STANDING_FRAME_MS as usize)
                % standing_frame_count(self.archetype),
        }
    }

    pub fn cloud_positions(self, now_ms: u64) -> (f32, f32) {
        let ticks = now_ms.saturating_sub(self.screen_started_ms) / SOURCE_TICK_MS;
        (
            source_sawtooth(-484, 800, -784, 3, ticks) as f32,
            source_sawtooth(500, -784, 800, -3, ticks) as f32,
        )
    }
}

pub const fn standing_frame_count(archetype: SourceArchetype) -> usize {
    match archetype {
        SourceArchetype::WarriorMale | SourceArchetype::WarriorFemale => 10,
        SourceArchetype::MageMale => 16,
        SourceArchetype::MageFemale
        | SourceArchetype::TaoistMale
        | SourceArchetype::TaoistFemale => 11,
    }
}

pub const fn action_frame_count(archetype: SourceArchetype) -> usize {
    match archetype {
        SourceArchetype::WarriorMale => 24,
        SourceArchetype::WarriorFemale | SourceArchetype::TaoistMale => 29,
        SourceArchetype::MageMale => 19,
        SourceArchetype::MageFemale => 20,
        SourceArchetype::TaoistFemale => 25,
    }
}

fn source_sawtooth(start: i64, boundary: i64, reset: i64, delta: i64, ticks: u64) -> i64 {
    debug_assert_ne!(delta, 0);
    let magnitude = delta.unsigned_abs();
    let distance_to_first_wrap = boundary.abs_diff(start);
    let first_wrap = distance_to_first_wrap / magnitude + 1;
    if ticks < first_wrap {
        return start + delta * ticks as i64;
    }
    let cycle = boundary.abs_diff(reset) / magnitude + 1;
    reset + delta * ((ticks - first_wrap) % cycle) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_archetype_plays_action_then_returns_to_standing() {
        // Arrange
        let mut animation = CharacterCreateAnimation::new(SourceArchetype::WarriorMale, 1_000);
        animation.play_action(SourceArchetype::TaoistFemale, 2_000);

        // Act
        let first = animation.hero_frame(2_000);
        let last = animation.hero_frame(2_000 + 24 * ACTION_FRAME_MS);
        let standing = animation.hero_frame(2_000 + 25 * ACTION_FRAME_MS);

        // Assert
        assert_eq!(
            first,
            HeroFrame {
                phase: HeroPhase::Action,
                index: 0
            }
        );
        assert_eq!(
            last,
            HeroFrame {
                phase: HeroPhase::Action,
                index: 24
            }
        );
        assert_eq!(standing.phase, HeroPhase::Standing);
    }

    #[test]
    fn prepared_action_waits_for_assets_before_starting_its_clock() {
        // Arrange
        let mut animation = CharacterCreateAnimation::new(SourceArchetype::WarriorMale, 1_000);
        animation.prepare_action(SourceArchetype::MageFemale);

        // Act
        let while_loading = animation.hero_frame(9_000);
        let started = animation.start_pending_action(10_000);
        let after_load = animation.hero_frame(10_000);

        // Assert
        assert_eq!(while_loading.phase, HeroPhase::Standing);
        assert_eq!(started, Some(SourceArchetype::MageFemale));
        assert_eq!(
            after_load,
            HeroFrame {
                phase: HeroPhase::Action,
                index: 0
            }
        );
    }

    #[test]
    fn ready_signal_is_emitted_only_once_per_prepared_action() {
        // Arrange
        let mut animation = CharacterCreateAnimation::new(SourceArchetype::WarriorMale, 1_000);
        animation.prepare_action(SourceArchetype::TaoistFemale);

        // Act
        let first = animation.start_pending_action(2_000);
        let repeated = animation.start_pending_action(2_001);

        // Assert
        assert_eq!(first, Some(SourceArchetype::TaoistFemale));
        assert_eq!(repeated, None);
    }

    #[test]
    fn standing_animation_loops_using_source_speed_four() {
        // Arrange
        let mut animation = CharacterCreateAnimation::new(SourceArchetype::WarriorMale, 500);

        // Act
        let first = animation.hero_frame(500);
        let next = animation.hero_frame(500 + STANDING_FRAME_MS);
        let looped = animation.hero_frame(500 + 10 * STANDING_FRAME_MS);

        // Assert
        assert_eq!(first.index, 0);
        assert_eq!(next.index, 1);
        assert_eq!(looped.index, 0);
    }

    #[test]
    fn clouds_follow_the_source_tick_deltas_and_wrap_boundaries() {
        // Arrange
        let animation = CharacterCreateAnimation::new(SourceArchetype::WarriorMale, 100);

        // Act
        let initial = animation.cloud_positions(100);
        let next = animation.cloud_positions(100 + SOURCE_TICK_MS);
        let wrapped = animation.cloud_positions(100 + 429 * SOURCE_TICK_MS);

        // Assert
        assert_eq!(initial, (-484.0, 500.0));
        assert_eq!(next, (-481.0, 497.0));
        assert_eq!(wrapped.0, -784.0);
    }
}
