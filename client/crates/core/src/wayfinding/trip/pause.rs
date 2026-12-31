//! What interrupts a trip: the jumps over low fences with the rest before
//! them, and what the player or an enemy does meanwhile.

use super::{distance, NavPoint, Trip, TripScene, TripState, TripStep};

/// The longest rest before a jump, and how long getting up takes.
const REST_MS: u64 = 120_000;
const STAND_MS: u64 = 800;
/// 打坐 gives 体力 every second or two. Without any for so long the character
/// does not sit; it sits down again, and gives up after so many times.
const NO_GAIN_MS: u64 = 5_000;
const MAX_SITS: u8 = 3;
/// A jump and the three seconds until the next one.
const JUMP_MS: u64 = 3_600;
const MAX_JUMPS: u8 = 3;
/// Standing at the point of a jump, or landed.
const AT_JUMP: f32 = 24.0;

/// 打坐 until there is enough 体力 for the next jump.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Rest {
    until: u64,
    /// The 体力 it has reached, and when.
    gained: (i64, u64),
    /// Sat down so often since then.
    sits: u8,
}

impl Trip {
    /// Why a careful trip ends here, if it does.
    pub(super) fn disturbed(
        &mut self,
        scene: &TripScene,
        steps: &mut Vec<TripStep>,
    ) -> Option<TripState> {
        if !self.careful {
            return None;
        }
        let Some(life) = self.life else {
            // 仙侣助手 that runs from before is switched off first.
            self.life = (!scene.assistant_running).then_some(scene.life);
            return None;
        };
        self.life = Some(scene.life);
        if scene.assistant_running {
            return Some(TripState::Ended(crate::tr!(
                "{}：仙侣助手开始了，不再走了",
                self.label
            )));
        }
        if scene.life >= life {
            return None;
        }
        if self.rest.is_some() {
            steps.push(TripStep::Stand);
        }
        Some(TripState::Ended(crate::tr!(
            "{}：受到攻击，停下了",
            self.label
        )))
    }

    /// Where the next jump starts, when there is one; jumps once it stands
    /// there.
    pub(super) fn next_hop(
        &mut self,
        scene: &TripScene,
        steps: &mut Vec<TripStep>,
    ) -> Option<Result<NavPoint, TripState>> {
        if scene.mounted {
            self.hops.clear();
        }
        let hop = *self.hops.first()?;
        if scene.walking {
            return Some(Ok(hop.from));
        }
        if distance(scene.pos, hop.land) <= AT_JUMP {
            self.hops.remove(0);
            self.jumps = 0;
            self.path.clear();
            self.tries = 0;
            return Some(Err(TripState::Going));
        }
        if distance(scene.pos, hop.from) > AT_JUMP {
            return Some(Ok(hop.from));
        }
        let tired = scene.stamina.0 < hop.stamina().min(scene.stamina.1);
        if let Some(rest) = &mut self.rest {
            if scene.stamina.0 > rest.gained.0 {
                rest.gained = (scene.stamina.0, scene.now_ms);
                rest.sits = 1;
            } else if scene.now_ms.saturating_sub(rest.gained.1) > NO_GAIN_MS {
                rest.gained.1 = scene.now_ms;
                rest.sits += 1;
                if rest.sits <= MAX_SITS {
                    steps.push(TripStep::Rest);
                }
            }
            let over = scene.now_ms >= rest.until || rest.sits > MAX_SITS;
            if !tired || over {
                self.rest = None;
                self.next_ms = scene.now_ms + STAND_MS;
                steps.push(TripStep::Stand);
            }
            if tired && over {
                return Some(Err(TripState::Ended(crate::tr!(
                    "{}：体力不够，恢复后再点一次",
                    self.label
                ))));
            }
            return Some(Err(TripState::Going));
        }
        if self.jumps >= MAX_JUMPS {
            return Some(Err(TripState::Ended(crate::tr!(
                "{}：隔着矮栏，请等体力恢复后跳过去，或骑上坐骑",
                self.label
            ))));
        }
        if tired {
            self.rest = Some(Rest {
                until: scene.now_ms + REST_MS,
                gained: (scene.stamina.0, scene.now_ms),
                sits: 1,
            });
            steps.push(TripStep::Rest);
            return Some(Err(TripState::Going));
        }
        self.jumps += 1;
        // The way to the take-off point does not lead back over the fence.
        self.path.clear();
        self.next_ms = scene.now_ms + JUMP_MS;
        steps.push(TripStep::Jump(hop.to));
        Some(Err(TripState::Going))
    }
}

/// What the player is told when the character sits down on the way.
pub fn rest_text() -> String {
    crate::tr!("体力不够跳过矮栏，先打坐一会儿").to_owned()
}
