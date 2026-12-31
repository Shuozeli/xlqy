//! Enhancing a piece star by star: the bar fills, the order goes out, the
//! answer comes back as a changed star or spent gems, and 自动冲星 begins
//! again. A run is for one piece, not for its place: it ends when something
//! else lies there, and every order names the star and piece it is for, so
//! the server drops one that comes late.

use super::WorkshopTarget;
use crate::equipment_workshop::{count_bag_item, enhance_preview_of};
use crate::equipment_progression::{InlayStack, RefineLine};
use crate::i18n::display_name;
use crate::world::{ItemInstance, WorldSnapshot};

/// Seconds the bar takes for one try, and for each of a run.
const ONCE_SECS: f64 = 0.75;
const RUN_SECS: f64 = 0.40;
/// Every try the server makes costs gems. When neither they nor the star have
/// changed that long after the order, it made none, and a run ends.
const ANSWER_SECS: f64 = 5.0;
const GEM: &str = "强化宝石";

/// What tells one piece from another in the same place. The server sends no
/// number for a piece.
#[derive(Debug, Clone, PartialEq)]
struct Piece {
    name: String,
    pet_name: String,
    pet_level: i64,
    fixed: [i64; 5],
    lines: (Vec<InlayStack>, Vec<RefineLine>),
}

impl Piece {
    fn of(item: &ItemInstance) -> Self {
        Self {
            name: item.name.clone(),
            pet_name: item.pet_name.clone(),
            pet_level: item.pet_level,
            fixed: [
                item.item_class,
                item.quality,
                i64::from(item.wu_xing),
                item.pet_aptitude,
                item.mount_tier,
            ],
            lines: (item.inlay_stacks.clone(), item.refine_lines.clone()),
        }
    }

    /// Whether `item` is this piece. A pet may have gained a level meanwhile.
    fn is(&self, item: &ItemInstance) -> bool {
        let mut now = Self::of(item);
        if (self.pet_level..=self.pet_level + 1).contains(&now.pet_level) {
            now.pet_level = self.pet_level;
        }
        *self == now
    }
}

/// One try on its way.
#[derive(Debug, Clone)]
pub struct ForgeCast {
    pub target: WorkshopTarget,
    pub label: String,
    pub started_at: f64,
    pub duration: f64,
    pub sent_at: Option<f64>,
    command: String,
    piece: Piece,
    star_before: i64,
    gems_before: u32,
}

#[derive(Debug, Clone)]
pub struct Forge {
    /// 自动冲星 stops at this star.
    pub goal: u8,
    pub running: bool,
    pub cast: Option<ForgeCast>,
    /// When the last try ended, and whether it gained a star.
    pub flash: Option<(f64, bool)>,
    /// How the last run ended.
    pub notice: Option<(bool, String)>,
}

impl Default for Forge {
    fn default() -> Self {
        Self {
            goal: 7,
            running: false,
            cast: None,
            flash: None,
            notice: None,
        }
    }
}

impl Forge {
    /// Begin one try, or with `run` tries up to [`Self::goal`].
    pub fn start(&mut self, target: WorkshopTarget, item: &ItemInstance, run: bool, now: f64) {
        let Some(place) = target.command("enhance") else {
            return;
        };
        let star = item.enchant.clamp(0, 16);
        let command = format!("{place}:{star}:{}", item.name);
        let name = if item.pet_name.is_empty() {
            display_name(&item.name)
        } else {
            item.pet_name.clone()
        };
        self.running = run;
        self.cast = Some(ForgeCast {
            target,
            label: if run {
                crate::tr!("自动淬炼 {} ({}★→{}★)", name, star, star + 1)
            } else {
                crate::tr!("淬炼 {} ({}★→{}★)", name, star, star + 1)
            },
            started_at: now,
            duration: if run { RUN_SECS } else { ONCE_SECS },
            sent_at: None,
            command,
            piece: Piece::of(item),
            star_before: item.enchant,
            gems_before: 0,
        });
    }

    pub fn stop(&mut self) {
        self.running = false;
        self.cast = None;
    }

    /// Move on to `now`; the order to send, if the bar is full.
    pub fn tick(&mut self, world: Option<&WorldSnapshot>, now: f64) -> Option<String> {
        let world = world?;
        let cast = self.cast.as_mut()?;
        let (target, before) = (cast.target, cast.star_before);
        let Some(item) = target.item(world).filter(|item| cast.piece.is(item)) else {
            self.give_up(crate::tr!("这一格的东西已经换了").into());
            return None;
        };
        let gems = count_bag_item(&world.bag, GEM);
        let Some(sent_at) = cast.sent_at else {
            if now - cast.started_at < cast.duration {
                return None;
            }
            if item.enchant != before {
                self.give_up(crate::tr!("星级已经变了").into());
                return None;
            }
            cast.gems_before = gems;
            cast.sent_at = Some(now);
            return Some(cast.command.clone());
        };
        if item.enchant == before && gems >= cast.gems_before {
            if now - sent_at >= ANSWER_SECS {
                self.give_up(crate::tr!("服务器没有强化，请看聊天栏的说明").into());
            }
            return None;
        }
        self.flash = Some((now, item.enchant > before));
        self.cast = None;
        if self.running {
            self.go_on(world, item, target, now);
        }
        None
    }

    /// End the try; a run says why.
    fn give_up(&mut self, why: String) {
        if self.running {
            self.notice = Some((false, crate::tr!("自动冲星已停止：{}", why)));
        }
        self.stop();
    }

    fn go_on(&mut self, world: &WorldSnapshot, item: &ItemInstance, target: WorkshopTarget, now: f64) {
        self.running = false;
        let step = enhance_preview_of(world, Some(item));
        if step.current_star >= self.goal.min(step.star_cap) {
            self.notice = Some((
                true,
                crate::tr!(
                    "自动冲星完成！「{}」已达到 {}★",
                    display_name(&item.name),
                    step.current_star
                ),
            ));
        } else if step.can_enhance {
            self.start(target, item, true, now);
        } else {
            self.notice = Some((false, crate::tr!("自动冲星已停止：{}", step.refusal_reason)));
        }
    }
}

#[cfg(test)]
#[path = "forge_tests.rs"]
mod tests;
