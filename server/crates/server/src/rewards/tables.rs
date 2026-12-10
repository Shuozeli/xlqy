//! Reward tables (design §3.3, raised 2026-11-22 when 藏珍阁 stopped selling
//! treasure keys; docs/rewards-core.md). 洗练石 comes from the 60/100 chests
//! and every 签到 milestone, 随机属性宝石 from 签到 and the 40/80/100 chests,
//! and treasure keys from the 20/60 chests (today's 五行 key), the 80/100
//! chests and every milestone (遗落宝箱钥匙).
//!
//! Two names are placeholders resolved per claim by [`Reward::resolved`]:
//! [`RANDOM_INLAY_GEM`] rolls one of the 19 single-attribute gems per unit
//! (the inlay declaration's weights, like `RewardEntry::RandomInlayGem`), and
//! [`TODAY_WUXING_KEY`] is [`wuxing_key_for`] the claim day. The ledger and
//! the claim message only ever see the resolved catalogue names. Every other
//! item name, and every resolution, is checked against the item catalogue by
//! `tests::reward_items_exist_in_the_catalogue`.

use std::borrow::Cow;

use rand::Rng;

/// One random single-attribute inlay gem per unit.
pub(crate) const RANDOM_INLAY_GEM: &str = xlqy3_shared::tr!("随机属性宝石");
/// The 五行 chest key of the claim day.
pub(crate) const TODAY_WUXING_KEY: &str = xlqy3_shared::tr!("今日五行宝箱钥匙");
/// 遗落宝箱钥匙 opens the 遗落宝箱 of the 宝洞.
pub(crate) const LOST_KEY: &str = xlqy3_shared::tr!("遗落宝箱钥匙");
/// The rotation of [`TODAY_WUXING_KEY`]: day number mod 5.
pub(crate) const WUXING_KEYS: [&str; 5] = [
    xlqy3_shared::tr!("金宝箱钥匙"),
    xlqy3_shared::tr!("木宝箱钥匙"),
    xlqy3_shared::tr!("水宝箱钥匙"),
    xlqy3_shared::tr!("火宝箱钥匙"),
    xlqy3_shared::tr!("土宝箱钥匙"),
];

/// Today's 五行 key: the server local calendar day number (the same
/// `inventory::source_local_day` that rolls every daily counter) mod 5, so
/// every character sees and gets the same key all day.
pub(crate) fn wuxing_key_for(day: i32) -> &'static str {
    WUXING_KEYS[day.rem_euclid(WUXING_KEYS.len() as i32) as usize]
}

/// One reward bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reward {
    pub(crate) gold: u32,
    pub(crate) numen: i32,
    /// 元宝, subject to the weekly cap.
    pub(crate) item_gold: u32,
    pub(crate) items: Cow<'static, [(&'static str, u16)]>,
}

impl Reward {
    const fn new(
        gold: u32,
        numen: i32,
        item_gold: u32,
        items: &'static [(&'static str, u16)],
    ) -> Self {
        Self {
            gold,
            numen,
            item_gold,
            items: Cow::Borrowed(items),
        }
    }

    /// The bundle a claim on `day` grants: placeholders become catalogue
    /// names. Rolled gems keep their roll order, merged per gem name.
    pub(crate) fn resolved(&self, day: i32, rng: &mut (impl Rng + ?Sized)) -> Self {
        let mut items: Vec<(&'static str, u16)> = Vec::with_capacity(self.items.len());
        let mut push = |name: &'static str, quantity: u16| match items
            .iter_mut()
            .find(|(existing, _)| *existing == name)
        {
            Some((_, total)) => *total += quantity,
            None => items.push((name, quantity)),
        };
        for &(name, quantity) in self.items.iter() {
            match name {
                RANDOM_INLAY_GEM => {
                    for _ in 0..quantity {
                        push(
                            crate::equipment_progression::inlay::roll_default_random_gem(rng),
                            1,
                        );
                    }
                }
                TODAY_WUXING_KEY => push(wuxing_key_for(day), quantity),
                _ => push(name, quantity),
            }
        }
        Self {
            items: Cow::Owned(items),
            ..self.clone()
        }
    }

    /// What a claim on `day` grants, for players: today's 五行 key is named;
    /// random gems stay 随机属性宝石.
    pub(crate) fn describe(&self, day: i32) -> String {
        let mut parts: Vec<String> = self
            .items
            .iter()
            .map(|&(name, quantity)| {
                let name = if name == TODAY_WUXING_KEY {
                    wuxing_key_for(day)
                } else {
                    name
                };
                format!("{name}×{quantity}")
            })
            .collect();
        if self.gold > 0 {
            parts.push(xlqy3_shared::tr!("仙币×{}", self.gold));
        }
        if self.numen > 0 {
            parts.push(xlqy3_shared::tr!("元神×{}", self.numen));
        }
        if self.item_gold > 0 {
            parts.push(xlqy3_shared::tr!("元宝×{}", self.item_gold));
        }
        parts.join("、")
    }
}

/// One 活跃度 chest.
#[derive(Debug, Clone)]
pub(crate) struct Chest {
    pub(crate) points: u16,
    pub(crate) reward: Reward,
    /// An extra item with a 1-in-N chance.
    pub(crate) bonus: Option<(&'static str, u32)>,
}

impl Chest {
    pub(crate) fn describe(&self, day: i32) -> String {
        let base = self.reward.describe(day);
        match self.bonus {
            Some((name, chance)) => xlqy3_shared::tr!(fmt "{base}，1/{chance}概率额外{name}×1"),
            None => base,
        }
    }
}

pub(crate) static CHESTS: [Chest; 5] = [
    Chest {
        points: 20,
        reward: Reward::new(30_000, 30, 0, &[(TODAY_WUXING_KEY, 1)]),
        bonus: None,
    },
    Chest {
        points: 40,
        reward: Reward::new(
            0,
            0,
            0,
            &[(xlqy3_shared::tr!("强化宝石"), 2), (RANDOM_INLAY_GEM, 1)],
        ),
        bonus: None,
    },
    Chest {
        points: 60,
        reward: Reward::new(
            0,
            50,
            0,
            &[
                (xlqy3_shared::tr!("强化幸运符"), 1),
                (xlqy3_shared::tr!("洗练石"), 2),
                (TODAY_WUXING_KEY, 1),
            ],
        ),
        bonus: None,
    },
    Chest {
        points: 80,
        reward: Reward::new(
            0,
            0,
            20,
            &[
                (xlqy3_shared::tr!("强化宝石"), 3),
                (RANDOM_INLAY_GEM, 1),
                (LOST_KEY, 1),
            ],
        ),
        bonus: None,
    },
    Chest {
        points: 100,
        reward: Reward::new(
            0,
            0,
            0,
            &[
                (xlqy3_shared::tr!("神器碎片"), 1),
                (xlqy3_shared::tr!("洗练石"), 3),
                (RANDOM_INLAY_GEM, 2),
                (LOST_KEY, 1),
            ],
        ),
        bonus: Some((xlqy3_shared::tr!("70级神器碎片"), 10)),
    },
];

/// 每日签到.
pub(crate) static SIGN_DAILY: Reward = Reward::new(
    50_000,
    50,
    0,
    &[(xlqy3_shared::tr!("强化宝石"), 1), (RANDOM_INLAY_GEM, 1)],
);

/// A 签到 milestone (cumulative signed days in the month).
#[derive(Debug, Clone)]
pub(crate) struct SignMilestone {
    pub(crate) days: u8,
    pub(crate) reward: Reward,
}

pub(crate) static SIGN_MILESTONES: [SignMilestone; 4] = [
    SignMilestone {
        days: 7,
        reward: Reward::new(
            0,
            0,
            50,
            &[
                (xlqy3_shared::tr!("强化宝石"), 3),
                (xlqy3_shared::tr!("洗练石"), 2),
                (RANDOM_INLAY_GEM, 2),
                (LOST_KEY, 1),
            ],
        ),
    },
    SignMilestone {
        days: 14,
        reward: Reward::new(
            0,
            0,
            80,
            &[
                (xlqy3_shared::tr!("强化幸运符"), 2),
                (xlqy3_shared::tr!("洗练石"), 3),
                (RANDOM_INLAY_GEM, 3),
                (LOST_KEY, 2),
            ],
        ),
    },
    SignMilestone {
        days: 21,
        reward: Reward::new(
            0,
            0,
            120,
            &[
                (xlqy3_shared::tr!("强化宝石"), 5),
                (xlqy3_shared::tr!("洗练石"), 3),
                (RANDOM_INLAY_GEM, 3),
                (LOST_KEY, 2),
            ],
        ),
    },
    SignMilestone {
        days: 28,
        reward: Reward::new(
            0,
            0,
            200,
            &[
                (xlqy3_shared::tr!("神器碎片"), 2),
                (xlqy3_shared::tr!("洗练石"), 5),
                (RANDOM_INLAY_GEM, 5),
                (LOST_KEY, 3),
            ],
        ),
    },
];

pub(crate) fn with_bonus(
    items: Cow<'static, [(&'static str, u16)]>,
    bonus: &'static str,
) -> Cow<'static, [(&'static str, u16)]> {
    let mut items = items.into_owned();
    items.push((bonus, 1));
    Cow::Owned(items)
}

/// `left` then `right` (item order kept, so a trial application of the sum
/// places items exactly like applying both in turn).
pub(crate) fn combine(left: &Reward, right: &Reward) -> Reward {
    let mut items = left.items.clone().into_owned();
    items.extend(right.items.iter().copied());
    Reward {
        gold: left.gold + right.gold,
        numen: left.numen + right.numen,
        item_gold: left.item_gold + right.item_gold,
        items: Cow::Owned(items),
    }
}
