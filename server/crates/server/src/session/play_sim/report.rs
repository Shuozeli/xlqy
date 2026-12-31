//! What a run brought, and the table of many runs.
#![cfg(test)]

use super::player::{Hero, Sim};
use std::collections::BTreeMap;
use std::fmt::Write;
use xlqy3_shared::formulas::exp_for_next_level_at_class;

#[derive(Debug, Clone, Default)]
pub(super) struct Books {
    hero: String,
    map: String,
    pub power: u64,
    pub stage: u8,
    pub level: u8,
    pub worn: usize,
    to_next_level: i64,
    pub kills: i64,
    elites: i64,
    pub deaths: u32,
    /// Times he walked into a portal and had to come back.
    pub carried_away: u32,
    exp: i64,
    money: i64,
    pub numen: i64,
    /// The level of every piece.
    equipment: Vec<u16>,
    gold_affixes: usize,
    /// Seconds in stretches of three minutes or more on one spot.
    pub idle: u32,
    bosses: i64,
    boss_seconds: f64,
    boss_life: i32,
    spot: (u16, u16),
    on_the_spot: u32,
    /// What recycling every piece would pay.
    recycled: i64,
    pub pet: super::pet_watch::PetWatch,
}

impl Books {
    pub(super) async fn open(sim: &Sim, hero: &Hero, map: &str) -> Self {
        let player = &sim.hero.player;
        let world = sim.world.lease().await;
        let stats = crate::effects::effective_player_stats(player, &world.data.skills);
        let record = world.v3.players.get(&player.name);
        let now = world.simulation_clock.unix_time_ms();
        let power =
            crate::v3_service::compute_player_combat_power(player, Some(stats), record, now);
        let stage = player.asc_class as u8;
        let next = exp_for_next_level_at_class(player.level, stage);
        Self {
            hero: hero.label(),
            map: map.to_string(),
            power: power.total_cp,
            stage,
            level: player.level,
            worn: player.inventory.equip.iter().flatten().count(),
            to_next_level: next - player.exp,
            exp: player.exp,
            money: player.gold as i64,
            numen: player.numen.into(),
            ..Self::default()
        }
    }

    /// Once a second: a player who fights changes his place all the time.
    pub(super) fn watch_idling(&mut self, sim: &Sim) {
        const TOO_LONG: u32 = 180;
        let player = &sim.hero.player;
        if self.spot != (player.x, player.y) {
            (self.spot, self.on_the_spot) = ((player.x, player.y), 0);
        }
        self.on_the_spot += 1;
        self.idle += match self.on_the_spot {
            TOO_LONG => TOO_LONG,
            longer if longer > TOO_LONG => 1,
            _ => 0,
        };
    }

    pub(super) async fn close(&mut self, sim: &Sim) {
        let player = &sim.hero.player;
        let world = sim.world.lease().await;
        self.exp = player.exp - self.exp;
        self.money = player.gold as i64 - self.money;
        self.numen = i64::from(player.numen) - self.numen;
        (self.kills, self.elites) = (sim.prey.kills, sim.prey.elites);
        (self.bosses, self.boss_life) = (sim.prey.bosses, sim.prey.boss_life);
        self.boss_seconds = sim.prey.boss_seconds;
        let yields = &crate::v3_config::current().equipment_rules.recycle_yields;
        // Who has killed nothing has no record yet.
        let record = world.v3.players.get(&player.name);
        for item in record.iter().flat_map(|record| &record.bag.equip_bag) {
            self.equipment.push(item.level);
            self.gold_affixes += usize::from(item.gold_affix_count() > 0);
            self.recycled += yields.get(&item.tier).map_or(0, |pays| pays.money as i64);
        }
    }
}

/// The runs of one character on one map together, the maps in their order.
fn grouped(done: &[Books]) -> BTreeMap<(usize, &str), Vec<&Books>> {
    let mut groups: BTreeMap<(usize, &str), Vec<&Books>> = BTreeMap::new();
    let maps = &crate::v3_config::current().map_policy.maps;
    for books in done {
        let order = maps.iter().position(|map| map.map_name == books.map);
        let key = (order.unwrap_or(usize::MAX), books.hero.as_str());
        groups.entry(key).or_default().push(books);
    }
    groups
}

/// How long one character needs for the world boss of a map.
pub(super) fn bosses(question: &str, done: &[Books]) -> String {
    let mut out = format!("### {question}\n\n");
    out += "| 地图 | 角色 | 战力 | 首领生命 | 打死 | 平均用时（秒） | 平均死亡 | 平均误入传送口 |\n|---|---|---|---|---|---|---|---|\n";
    for runs in grouped(done).values() {
        let won: Vec<_> = runs.iter().filter(|books| books.bosses > 0).collect();
        let seconds = won.iter().map(|books| books.boss_seconds).sum::<f64>() / won.len() as f64;
        let deaths: u32 = runs.iter().map(|books| books.deaths).sum();
        let away: u32 = runs.iter().map(|books| books.carried_away).sum();
        let first = runs[0];
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {}/{} | {} | {:.1} | {:.1} |",
            first.map,
            first.hero,
            first.power,
            first.boss_life,
            won.len(),
            runs.len(),
            if won.is_empty() { "—".into() } else { format!("{seconds:.0}") },
            f64::from(deaths) / runs.len() as f64,
            f64::from(away) / runs.len() as f64,
        );
    }
    out
}

/// What the pet did in every 100 seconds with something to fight.
pub(super) fn pets(done: &[Books]) -> String {
    let mut out = "| 地图 | 角色 | 有怪打的秒数 | 宠物出手% | 赶路% | 有目标没动% | 没目标% | 倒下% | 怪物盯着宠物或召唤兽% |\n|---|---|---|---|---|---|---|---|---|\n".to_string();
    for runs in grouped(done).values() {
        let sum = |of: fn(&super::pet_watch::PetWatch) -> u32| {
            runs.iter().map(|books| of(&books.pet)).sum::<u32>()
        };
        let fights = sum(|pet| pet.fights);
        let share = |part: u32, all: u32| 100.0 * f64::from(part) / f64::from(all.max(1));
        let companions = sum(|pet| pet.after_companions);
        let _ = writeln!(
            out,
            "| {} | {} | {fights} | {:.0} | {:.0} | {:.0} | {:.0} | {:.0} | {:.0} |",
            runs[0].map,
            runs[0].hero,
            share(sum(|pet| pet.strikes), fights),
            share(sum(|pet| pet.runs), fights),
            share(sum(|pet| pet.stands), fights),
            share(sum(|pet| pet.no_target), fights),
            share(sum(|pet| pet.fallen), fights),
            share(companions, companions + sum(|pet| pet.after_player)),
        );
    }
    out
}

/// A Markdown table: one line per map and character, averages per hour.
pub(super) fn table(question: &str, minutes: u64, done: &[Books]) -> String {
    let mut out = format!("### {question}\n\n");
    out += "| 地图 | 推荐战力 | 角色 | 战力 | 杀怪/时（最少–最多） | 其中精英 | 停工分钟/时 | 死亡/时 | 误入传送口/时 | 经验/时 | 升一级要 | 掉钱/时 | 装备/时 | 装备等级 | 带金词条 | 全回收得钱 | 元神/时 |\n";
    out += "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n";
    for runs in grouped(done).values() {
        let hours = minutes as f64 / 60.0;
        let mean = |of: &dyn Fn(&Books) -> f64| {
            runs.iter().map(|books| of(books)).sum::<f64>() / runs.len() as f64 / hours
        };
        let kills = || runs.iter().map(|books| books.kills as f64 / hours);
        let first = runs[0];
        let policy = crate::v3_config::current().policy_for_map(&first.map);
        let exp = mean(&|books| books.exp as f64);
        let level = match exp > 0.0 && first.to_next_level > 0 {
            true => format!("{:.0} 小时", first.to_next_level as f64 / exp),
            false => "—".to_string(),
        };
        let levels = || runs.iter().flat_map(|books| &books.equipment);
        let pieces = match (levels().min(), levels().max()) {
            (Some(lowest), Some(highest)) => format!("{lowest}–{highest}"),
            _ => "—".to_string(),
        };
        let _ = writeln!(
            out,
            "| {} | {}–{} | {} {}飞{}级 | {} | {:.0}（{:.0}–{:.0}） | {:.0} | {:.0} | {:.1} | {:.1} | {:.0} | {level} | {:.0} | {:.0} | {pieces} | {:.1} | {:.0} | {:.0} |",
            first.map,
            policy.recommended_cp_min,
            policy.recommended_cp_optimal,
            first.hero,
            first.stage,
            first.level,
            first.power,
            mean(&|books| books.kills as f64),
            kills().fold(f64::MAX, f64::min),
            kills().fold(0.0, f64::max),
            mean(&|books| books.elites as f64),
            mean(&|books| f64::from(books.idle) / 60.0),
            mean(&|books| books.deaths.into()),
            mean(&|books| books.carried_away.into()),
            exp,
            mean(&|books| books.money as f64),
            mean(&|books| books.equipment.len() as f64),
            mean(&|books| books.gold_affixes as f64),
            mean(&|books| books.recycled as f64),
            mean(&|books| books.numen as f64),
        );
    }
    out
}
