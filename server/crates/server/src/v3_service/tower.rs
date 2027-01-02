use super::*;
use crate::reward_grant::RewardEntry;

fn week_key(week_id: i64) -> String {
    format!("week-{week_id}")
}

/// The prize of one rank of the weekly ranking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TowerPrize {
    pub(crate) rank: u32,
    pub(crate) rewards: Vec<RewardEntry>,
    pub(crate) title_id: Option<String>,
}

impl V3RuntimeService {
    /// The best result of a character in a week; a worse or the same one
    /// changes nothing. The next save writes it.
    pub fn record_tower_entry_cached(&mut self, week_key: &str, entry: TowerRankingEntry) {
        let rows = self
            .tower_week_cache
            .entry(week_key.to_string())
            .or_default();
        match rows.iter_mut().find(|r| r.player_name == entry.player_name) {
            Some(known)
                if entry.highest_floor > known.highest_floor
                    || (entry.highest_floor == known.highest_floor
                        && entry.clear_time_ms < known.clear_time_ms) =>
            {
                known.clone_from(&entry);
            }
            // Rows of before 2026-12-27 name a wrong profession.
            Some(known) if entry.profession != known.profession => {
                known.profession.clone_from(&entry.profession);
                let known = known.clone();
                self.unsaved.tower.push((week_key.to_owned(), known));
                return;
            }
            Some(_) => return,
            None => rows.push(entry.clone()),
        }
        sort_tower_ranking(rows);
        self.unsaved.tower.push((week_key.to_owned(), entry));
    }

    /// The key of the week `now_ms` is in: the same week (Monday 00:00 to
    /// Sunday 24:00, server time) as the character's own progress.
    pub fn current_week_key(now_ms: u64) -> String {
        week_key(crate::dungeon::week_id_for_day(
            crate::dungeon::local_day_at(now_ms),
        ))
    }

    /// Put the character's progress of this week into the ranking: a floor it
    /// cleared or swept, or one an older save brought along.
    pub(crate) fn record_tower_progress(&mut self, player: &PlayerState) {
        let week = &player.tower.week;
        if week.best_floor == 0 {
            return;
        }
        self.record_tower_entry_cached(
            &week_key(week.week_id),
            TowerRankingEntry {
                player_name: player.name.clone(),
                profession: player.profession.display_name().into(),
                highest_floor: u32::from(week.best_floor),
                clear_time_ms: week.elapsed_ms,
            },
        );
    }

    /// The first `size` of the week `week_id`.
    pub(crate) fn tower_board(&self, week_id: i64, size: usize) -> &[TowerRankingEntry] {
        let rows = self
            .tower_week_cache
            .get(&week_key(week_id))
            .map_or(&[][..], Vec::as_slice);
        &rows[..rows.len().min(size)]
    }

    /// What `name` won in the finished week `week_id`. Its ranking does not
    /// change any more, so it is the same whenever the character asks.
    pub(crate) fn tower_prize(&self, week_id: i64, name: &str) -> Option<TowerPrize> {
        let cfg = v3_config::current();
        let place = self
            .tower_board(week_id, usize::MAX)
            .iter()
            .position(|row| row.player_name == name)?;
        let rank = u32::try_from(place + 1).ok()?;
        let tier = ranking_tier(rank, &cfg.dungeons_dailies)?;
        let items = [
            ("天兽令", tier.beast_tokens),
            ("强化宝石", tier.enhance_gems),
        ];
        let money = (tier.money > 0).then_some(RewardEntry::Gold { amount: tier.money });
        Some(TowerPrize {
            rank,
            rewards: money
                .into_iter()
                .chain(
                    items
                        .into_iter()
                        .filter(|(_, count)| *count > 0)
                        .map(|(name, count)| RewardEntry::Item {
                            name: name.to_owned(),
                            count,
                        }),
                )
                .collect(),
            title_id: tier.title_id.clone(),
        })
    }

    /// Give a ranking title that runs from the end of the week it was won
    /// in; its name, or `None` when that time is over already.
    pub(crate) fn grant_weekly_title(
        &mut self,
        player: &PlayerState,
        title_id: &str,
        won_at_ms: u64,
        now_ms: u64,
    ) -> Option<String> {
        let cfg = v3_config::current();
        let rec = self.ensure_player_record(player);
        let mut titles = rec.titles.clone();
        let won = unlock_title(&mut titles, &cfg.titles, title_id, won_at_ms).ok()?;
        if won.expires_at_ms != 0 && won.expires_at_ms <= now_ms {
            return None;
        }
        rec.titles = titles;
        let rec = rec.clone();
        self.unsaved.record(&rec);
        Some(won.title_name)
    }

    /// A floor of the 通天塔 the character really cleared or swept
    /// (`session/instance.rs`), after its own progress has it. Puts it in the
    /// ranking and, the first time this week, pays 3.0's floor reward.
    pub fn record_authoritative_tower_floor_clear(
        &mut self,
        player: &mut PlayerState,
        catalogue: &crate::items::ItemCatalogue,
        floor: u32,
        first_this_week: bool,
        now_ms: u64,
    ) -> String {
        let cfg = v3_config::current();
        self.ensure_player_record(player);
        let name = player.name.clone();
        let clamped_floor = floor.clamp(1, 30);
        self.record_tower_progress(player);
        if first_this_week {
            let reward = tower_floor_reward(clamped_floor, true, &cfg.dungeons_dailies);
            credit_money(
                &mut player.gold,
                reward.money,
                cfg.economy.currency.max_balance,
            );
            let items = [
                (xlqy3_shared::tr!("强化宝石"), 1 + reward.enhance_gems),
                (xlqy3_shared::tr!("精致升级宝石"), reward.upgrade_gems),
                (xlqy3_shared::tr!("天兽令"), reward.beast_tokens),
            ];
            if let Some(rec) = self.players.get_mut(&name) {
                for (item, count) in items.iter().filter(|(_, count)| *count > 0) {
                    let left = world_bag::add_stack_to_bag_or_store(
                        &mut player.inventory,
                        catalogue,
                        item,
                        u64::from(*count),
                        false,
                    );
                    if left > 0 {
                        rec.bag.add_item(*item, 0, left, false, vec![]);
                    }
                }
                if clamped_floor >= 10 {
                    let _ = unlock_title(&mut rec.titles, &cfg.titles, "tower_floor_10", now_ms);
                }
                if clamped_floor >= 20 {
                    let _ = unlock_title(&mut rec.titles, &cfg.titles, "tower_floor_20", now_ms);
                }
                if clamped_floor >= 30 {
                    let _ = unlock_title(&mut rec.titles, &cfg.titles, "tower_floor_30", now_ms);
                }
                self.unsaved.record(rec);
            }
            let items = items
                .iter()
                .filter(|(_, count)| *count > 0)
                .map(|(item, count)| format!("{item}×{count}"))
                .collect::<Vec<_>>()
                .join("、");
            xlqy3_shared::tr!(
                "【通天塔本周首通】第 {} 层通关！获得 {} 钱与{}，已更新本周排行榜",
                clamped_floor,
                xlqy3_shared::v3::currency::format_money_zh(reward.money),
                items
            )
        } else {
            xlqy3_shared::tr!(fmt "通天塔第 {clamped_floor} 层通关成绩已同步至本周排行榜")
        }
    }
}
