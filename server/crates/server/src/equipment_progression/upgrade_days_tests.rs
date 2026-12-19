//! How often a player sees real gear progress under the 强化 rules in force
//! (docs/design/afk-quest-reward-design.md section 11).
//!
//! A small model, not the progression simulation: the weekly income is what
//! docs/progression-report.md states for the two player types, the player
//! spends it every day on the weakest piece, and only days that beat the best
//! a slot ever had count. 强化, 洗练 and the inlay prices are the server's own
//! functions and tables.
#![cfg(test)]
use std::path::Path;
use std::sync::OnceLock;

use rand::{rngs::StdRng, SeedableRng};
use xlqy3_shared::equipment_progression::{EquipmentProgress, RefineTier};
use xlqy3_shared::models::PlayerState;

use super::inlay_declaration::InlayRules;
use super::refine_declaration::RefineRules;
use crate::crafting::CraftingCatalogue;
use crate::items::ItemCatalogue;

const SLOTS: usize = 8;
/// 藏仙's prices of a new level 60 神器, one per slot (two rings).
const FRAGMENTS: [f64; SLOTS] = [6.0, 6.0, 7.0, 7.0, 7.0, 8.0, 9.0, 10.0];
/// One template per level of the same weapon line.
const PIECES: [(u8, &str); 3] = [(50, "闪电刀"), (60, "霜冥刃"), (70, "古锭刀")];
const DAYS: usize = 90;
const RUNS: u64 = 60;

/// Income a week.
struct Income {
    gold: f64,
    numen: f64,
    /// With the 强化宝石 a player picks in 每日任务.
    gems: f64,
    fragments: f64,
    /// 无瑕升级宝石 and, as many, 完美升级宝石.
    upgrade_gems: f64,
    stones: f64,
    inlay_gems: f64,
}

const TWO_HOURS: Income = Income {
    gold: 2_709_461.0,
    numen: 25_378.0,
    gems: 57.4 + 21.0,
    fragments: 8.2,
    upgrade_gems: 1.9,
    stones: 48.2,
    inlay_gems: 90.0,
};

/// The fragments are the 0.2 a week of before plus one every third day from
/// the 40 point chest.
const HALF_HOUR: Income = Income {
    gold: 1_413_823.0,
    numen: 16_445.0,
    gems: 31.9 + 7.0,
    fragments: 0.2 + 7.0 / 3.0,
    upgrade_gems: 1.2,
    stones: 7.2,
    inlay_gems: 41.0,
};

/// What the player does with 神器碎片.
#[derive(Clone, Copy, PartialEq)]
enum Fragments {
    /// 藏仙: a new 神器 at +0 for the first slot it can pay.
    Exchange,
    /// The same, but after the first one only when every piece is at +6.
    ExchangeLate,
    /// 欧冶子: ten fragments turn a 仙器 into the 神器 and keep its stars.
    Forge { gold: f64, numen: f64 },
}

#[derive(Clone, Copy)]
struct Plan {
    /// The rules before 2026-12-17.
    original: bool,
    fragments: Fragments,
}

const PLAN: Plan = Plan {
    original: false,
    fragments: Fragments::Exchange,
};

struct Catalogues {
    items: ItemCatalogue,
    crafting: CraftingCatalogue,
    original: CraftingCatalogue,
    refine: RefineRules,
}

fn catalogues() -> &'static Catalogues {
    static CATALOGUES: OnceLock<Catalogues> = OnceLock::new();
    CATALOGUES.get_or_init(|| {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let items = ItemCatalogue::load(&data).expect("items");
        let load = || CraftingCatalogue::load(&data, &items).expect("crafting");
        let (crafting, original) = (load(), load().with_original_enhancement_rules());
        let refine = RefineRules::load(&data, &items).expect("refine");
        Catalogues {
            items,
            crafting,
            original,
            refine,
        }
    })
}

#[derive(Clone, Copy)]
struct Piece {
    tier: usize,
    artifact: bool,
    star: u8,
    best: f64,
    lines: u32,
}

impl Piece {
    fn power(&self) -> f64 {
        let class = if self.artifact { 3.0 } else { 2.5 };
        f64::from(PIECES[self.tier].0) * class * 1.15_f64.powi(i32::from(self.star))
    }

    fn cap(&self) -> u8 {
        if self.artifact {
            16
        } else {
            7
        }
    }

    /// Whether the piece now beats everything this slot ever held.
    fn improved(&mut self) -> bool {
        let better = self.power() > self.best * 1.000_1;
        self.best = self.best.max(self.power());
        better
    }
}

/// What one simulated player reached.
#[derive(Default)]
struct Run {
    /// A new best star, a 神器 or a level, day by day.
    gear: Vec<bool>,
    /// The same, or an inlay layer or a better 洗练.
    any: Vec<bool>,
    first_artifact: Option<usize>,
    all_six: Option<usize>,
    first_seventy: Option<usize>,
    all_seventy: Option<usize>,
}

struct Player {
    original: bool,
    state: PlayerState,
    pieces: [Piece; SLOTS],
    gold: f64,
    numen: f64,
    gems: f64,
    rng: StdRng,
}

impl Player {
    /// One real 强化 of piece `index`; `false` when it cannot be paid.
    fn enhance(&mut self, index: usize, today: i32) -> bool {
        let Catalogues {
            items,
            crafting,
            original,
            ..
        } = catalogues();
        let crafting = if self.original { original } else { crafting };
        let piece = &mut self.pieces[index];
        let mut item = items.new_slot(PIECES[piece.tier].1, 1).expect("piece");
        item.item_class = if piece.artifact { 4 } else { 3 };
        item.enchant = piece.star;
        self.state.inventory.craft[0] = Some(item);
        self.state.inventory.bag[0] =
            (self.gems >= 1.0).then(|| items.new_slot("强化宝石", self.gems as u16).expect("gems"));
        (self.state.gold, self.state.numen) = (self.gold as u64, self.numen as i32);
        let outcome = crafting
            .enhance_source_equipment(&mut self.state, items, today, &mut self.rng)
            .expect("enhancement");
        self.gold -= outcome.gold_spent as f64;
        self.numen -= f64::from(outcome.numen_spent);
        if outcome.changed {
            self.gems -= f64::from(outcome.gem_quantity);
            piece.star = outcome.star_after;
        }
        outcome.changed
    }

    /// The weakest piece that still takes a star.
    fn lowest(&self) -> Option<usize> {
        (0..SLOTS)
            .filter(|&index| self.pieces[index].star < self.pieces[index].cap())
            .min_by_key(|&index| self.pieces[index].star)
    }

    /// The best piece today's 每日必成 can take up with the gems in the bag.
    fn for_the_sure_success(&self) -> Option<usize> {
        (0..SLOTS)
            .filter(|&index| {
                let piece = &self.pieces[index];
                piece.star < piece.cap().min(10) && self.gems >= f64::from(piece.star) + 1.0
            })
            .max_by_key(|&index| self.pieces[index].star)
    }
}

fn simulate(income: &Income, plan: Plan, seed: u64) -> Run {
    let mut player = Player {
        original: plan.original,
        state: PlayerState::default(),
        pieces: [Piece {
            tier: 0,
            artifact: false,
            star: 0,
            best: 125.0,
            lines: 0,
        }; SLOTS],
        gold: 0.0,
        numen: 0.0,
        gems: 0.0,
        rng: StdRng::seed_from_u64(seed),
    };
    let rules = InlayRules::embedded();
    let mut inlay_gems = vec![0_u32; rules.stats.len()];
    let mut layers = vec![[0_u16; SLOTS]; rules.stats.len()];
    let mut refine_pity = EquipmentProgress::default();
    let (mut fragments, mut flawless, mut perfect) = (0.0, 0.0, 0.0);
    let (mut stones, mut rolled_gems) = (0.0, 0.0);
    let mut run = Run::default();
    for day in 1..=DAYS * 2 {
        player.gold += income.gold / 7.0;
        player.numen += income.numen / 7.0;
        player.gems += income.gems / 7.0;
        fragments += income.fragments / 7.0;
        flawless += income.upgrade_gems / 7.0;
        perfect += income.upgrade_gems / 7.0;
        stones += income.stones / 7.0;
        rolled_gems += income.inlay_gems / 7.0;
        let mut gear = false;

        if let Some(slot) = (0..SLOTS).find(|&slot| !player.pieces[slot].artifact) {
            let ready = match plan.fragments {
                Fragments::Exchange => true,
                Fragments::ExchangeLate => {
                    run.first_artifact.is_none()
                        || player.pieces.iter().all(|piece| piece.star >= 6)
                }
                Fragments::Forge { gold, numen } => player.gold >= gold && player.numen >= numen,
            };
            let keeps_stars = matches!(plan.fragments, Fragments::Forge { .. });
            let price = if keeps_stars { 10.0 } else { FRAGMENTS[slot] };
            if ready && fragments >= price && player.pieces[slot].tier < 2 {
                fragments -= price;
                let piece = &mut player.pieces[slot];
                piece.artifact = true;
                if let Fragments::Forge { gold, numen } = plan.fragments {
                    player.gold -= gold;
                    player.numen -= numen;
                } else {
                    (piece.tier, piece.star) = (1, 0);
                }
                run.first_artifact.get_or_insert(day);
                gear = true;
            }
        }
        // 升级装备: 4 or 5 gems of the piece's class.
        for slot in 0..SLOTS {
            let piece = &mut player.pieces[slot];
            let purse = if piece.artifact {
                &mut perfect
            } else {
                &mut flawless
            };
            let price = [4.0, 5.0, f64::INFINITY][piece.tier];
            let stars: f64 = (0..piece.star).map(|star| f64::from(star + 1)).sum();
            let class = if piece.artifact { 4.0 } else { 3.0 };
            let (gold, numen) = (stars * 1_000.0 * class, stars * 12.5 * class);
            // Before: the 炼化 gap of millions stood in the way.
            if !plan.original && *purse >= price && player.gold >= gold && player.numen >= numen {
                *purse -= price;
                player.gold -= gold;
                player.numen -= numen;
                piece.tier += 1;
            }
        }
        let today = day as i32;
        if let Some(index) = player.for_the_sure_success().filter(|_| !plan.original) {
            player.enhance(index, today);
        }
        while let Some(index) = player.lowest() {
            if !player.enhance(index, today) {
                break;
            }
        }
        for piece in &mut player.pieces {
            gear |= piece.improved();
        }

        // 镶嵌: each gem goes where its next layer is cheapest.
        let mut any = gear;
        while rolled_gems >= 1.0 {
            rolled_gems -= 1.0;
            let gem = rules.roll_random_gem(&mut player.rng).expect("gem");
            let stat = rules
                .stats
                .iter()
                .position(|rule| rule.gem == gem)
                .expect("stat");
            inlay_gems[stat] += 1;
            let slot = (0..SLOTS)
                .min_by_key(|&slot| layers[stat][slot])
                .expect("slot");
            let cost = rules.stats[stat].next_cost(layers[stat][slot]);
            if inlay_gems[stat] >= cost {
                inlay_gems[stat] -= cost;
                layers[stat][slot] += 1;
                any = true;
            }
        }
        // 洗练: roll the weakest piece, keep a better sum of tiers.
        while stones >= 1.0 {
            stones -= 1.0;
            let piece = player
                .pieces
                .iter_mut()
                .min_by_key(|piece| piece.lines)
                .expect("piece");
            let rolled = super::refine::roll_candidate(
                &catalogues().refine,
                &mut refine_pity,
                &[],
                if piece.artifact { 3 } else { 2 },
                0,
                &mut player.rng,
            );
            let rank = |tier| {
                1 + RefineTier::ALL
                    .iter()
                    .position(|known| *known == tier)
                    .unwrap() as u32
            };
            let sum: u32 = rolled.iter().map(|line| rank(line.tier)).sum();
            if sum > piece.lines {
                piece.lines = sum;
                any = true;
            }
        }
        run.gear.push(gear);
        run.any.push(any);
        let pieces = &player.pieces;
        if pieces.iter().all(|piece| piece.star >= 6) {
            run.all_six.get_or_insert(day);
        }
        if pieces.iter().any(|piece| piece.tier == 2) {
            run.first_seventy.get_or_insert(day);
        }
        if pieces.iter().all(|piece| piece.tier == 2) {
            run.all_seventy.get_or_insert(day);
        }
    }
    run
}

/// The measured numbers of one player type over all seeds.
#[derive(Debug)]
#[allow(dead_code)] // some numbers are only printed
struct Summary {
    /// Percent of days 1-30 and 31-90 with a new best star, 神器 or level.
    gear: [f64; 2],
    /// The same with inlay layers and better 洗练.
    any: [f64; 2],
    /// Longest wait in days, median and worst run.
    gap_gear: [usize; 2],
    gap_any: [usize; 2],
    first_artifact: usize,
    all_six: usize,
    first_seventy: usize,
    all_seventy: usize,
}

fn summary(income: &Income, plan: Plan) -> Summary {
    let runs: Vec<Run> = (0..RUNS).map(|seed| simulate(income, plan, seed)).collect();
    let percent = |days: fn(&Run) -> &Vec<bool>, from: usize, to: usize| {
        let hits: usize = runs
            .iter()
            .map(|run| days(run)[from..to].iter().filter(|hit| **hit).count())
            .sum();
        hits as f64 * 100.0 / (runs.len() * (to - from)) as f64
    };
    let gap = |days: fn(&Run) -> &Vec<bool>| {
        let mut gaps: Vec<usize> = runs
            .iter()
            .map(|run| {
                days(run)[..DAYS]
                    .split(|hit| *hit)
                    .map(<[bool]>::len)
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        gaps.sort_unstable();
        [gaps[gaps.len() / 2], gaps[gaps.len() - 1]]
    };
    let median = |day: fn(&Run) -> Option<usize>| {
        let mut days: Vec<usize> = runs.iter().map(|run| day(run).unwrap_or(999)).collect();
        days.sort_unstable();
        days[days.len() / 2]
    };
    Summary {
        gear: [
            percent(|run| &run.gear, 0, 30),
            percent(|run| &run.gear, 30, DAYS),
        ],
        any: [
            percent(|run| &run.any, 0, 30),
            percent(|run| &run.any, 30, DAYS),
        ],
        gap_gear: gap(|run| &run.gear),
        gap_any: gap(|run| &run.any),
        first_artifact: median(|run| run.first_artifact),
        all_six: median(|run| run.all_six),
        first_seventy: median(|run| run.first_seventy),
        all_seventy: median(|run| run.all_seventy),
    }
}

#[test]
fn two_hours_a_day_meet_the_upgrade_day_targets() {
    // Arrange
    let income = TWO_HOURS;

    // Act
    let reached = summary(&income, PLAN);

    // Assert: every day, then 70 %, never more than 3 days without one.
    assert!(
        reached.any[0] >= 99.5 && reached.any[1] >= 70.0,
        "{reached:?}"
    );
    assert!(reached.gap_any[0] <= 3, "{reached:?}");
    assert!(
        reached.first_artifact <= 9 && reached.first_seventy <= 21,
        "{reached:?}"
    );
}

#[test]
fn half_an_hour_a_day_meets_the_upgrade_day_targets() {
    // Arrange
    let income = HALF_HOUR;

    // Act
    let reached = summary(&income, PLAN);

    // Assert: 90 %, then 50 %, never more than 5 days without one.
    assert!(
        reached.any[0] >= 90.0 && reached.any[1] >= 50.0,
        "{reached:?}"
    );
    assert!(reached.gap_any[0] <= 5, "{reached:?}");
    assert!(
        reached.first_artifact <= 30 && reached.first_seventy <= 45,
        "{reached:?}"
    );
}

/// The table of section 11: `-- --ignored --nocapture upgrade_days_report`.
#[test]
#[ignore = "prints the numbers of the design document"]
fn upgrade_days_report() {
    let forge = |gold, numen| Plan {
        fragments: Fragments::Forge { gold, numen },
        ..PLAN
    };
    let before = Income {
        fragments: 0.2,
        ..HALF_HOUR
    };
    for (name, income, was) in [("2h", &TWO_HOURS, &TWO_HOURS), ("30m", &HALF_HOUR, &before)] {
        let original = Plan {
            original: true,
            ..PLAN
        };
        println!("{name} before        {:?}", summary(was, original));
        println!("{name} now           {:?}", summary(income, PLAN));
        let late = Plan {
            fragments: Fragments::ExchangeLate,
            ..PLAN
        };
        println!("{name} +6 first      {:?}", summary(income, late));
        println!(
            "{name} forge today   {:?}",
            summary(income, forge(1_200_000.0, 30_000.0))
        );
        println!(
            "{name} forge numen/8 {:?}",
            summary(income, forge(1_200_000.0, 3_750.0))
        );
        println!(
            "{name} forge both/8  {:?}",
            summary(income, forge(150_000.0, 3_750.0))
        );
    }
}
