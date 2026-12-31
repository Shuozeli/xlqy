use super::*;

impl V3RuntimeService {
    /// Periodic server tick:
    /// 1. Rotates 90-min 华中 「灵气潮汐」 and emits server-wide broadcast on change.
    /// 2. Spawns any due fixed/rare World Bosses and emits clickable coord broadcasts.
    pub fn tick<R: Rng + ?Sized>(&mut self, now_ms: u64, rng: &mut R) -> Vec<String> {
        let cfg = v3_config::current();
        let mut broadcasts = Vec::new();

        // 1. Luck Tide rotation broadcast
        let board = build_sky_board_snapshot(now_ms, &cfg.dynamic_rates);
        if self.last_tide_window != Some(board.luck_tide.window_index) {
            self.last_tide_window = Some(board.luck_tide.window_index);
            broadcasts.push(luck_tide_broadcast_message(now_ms));
        }

        // 2. Initialize & spawn due World Bosses
        for fb in &cfg.world_bosses.fixed_bosses {
            let entry = self
                .bosses
                .entry(fb.id.clone())
                .or_insert_with(|| LiveBossInstance {
                    boss_id: fb.id.clone(),
                    name: fb.name.clone(),
                    map_name: fb.map_name.clone(),
                    coord: fb.spawn_points[0],
                    kind: BossKind::Fixed,
                    alive: false,
                    next_spawn_ms: now_ms,
                    damage_ledger: BossDamageLedger::default(),
                });
            if !entry.alive && now_ms >= entry.next_spawn_ms {
                let pt = fb.spawn_points[rng.gen_range(0..fb.spawn_points.len())];
                entry.coord = pt;
                entry.alive = true;
                entry.damage_ledger = BossDamageLedger::default();
                broadcasts.push(format_boss_spawn_announcement(
                    &fb.name,
                    &fb.map_name,
                    pt,
                    false,
                ));
                self.unsaved.bosses = true;
            }
        }
        if cfg.world_bosses.simultaneous_rare_wave {
            let wave_due = self.next_rare_wave_ms.map_or(true, |t| now_ms >= t);
            if wave_due && !cfg.world_bosses.rare_world_bosses.is_empty() {
                let mut spawned_maps = Vec::new();
                let mut wave_lines = Vec::new();
                for rb in &cfg.world_bosses.rare_world_bosses {
                    let entry =
                        self.bosses
                            .entry(rb.id.clone())
                            .or_insert_with(|| LiveBossInstance {
                                boss_id: rb.id.clone(),
                                name: rb.name.clone(),
                                map_name: rb.map_name.clone(),
                                coord: rb.spawn_points[0],
                                kind: BossKind::Rare,
                                alive: false,
                                next_spawn_ms: now_ms,
                                damage_ledger: BossDamageLedger::default(),
                            });
                    if !entry.alive {
                        let pt = rb.spawn_points[rng.gen_range(0..rb.spawn_points.len())];
                        entry.coord = pt;
                        entry.alive = true;
                        entry.damage_ledger = BossDamageLedger::default();
                        spawned_maps.push(rb.map_name.clone());
                        wave_lines.push(format_boss_spawn_announcement(
                            &rb.name,
                            &rb.map_name,
                            pt,
                            true,
                        ));
                    }
                }
                let wave_mins = cfg.world_bosses.rare_wave_interval_minutes.max(
                    cfg.world_bosses
                        .rare_world_bosses
                        .first()
                        .map(|b| b.respawn_minutes)
                        .unwrap_or(240),
                );
                self.next_rare_wave_ms = Some(now_ms.saturating_add(effective_boss_respawn_ms(
                    wave_mins,
                    board.period.boss_respawn_mult,
                )));
                self.unsaved.bosses = true;
                if !spawned_maps.is_empty() {
                    broadcasts.push(xlqy3_shared::tr!(
                        "【全服稀有大Boss齐刷】{} 只稀有大Boss已同时降临 {}！",
                        spawned_maps.len(),
                        spawned_maps.join("、")
                    ));
                    broadcasts.extend(wave_lines);
                }
            }
        } else {
            for rb in &cfg.world_bosses.rare_world_bosses {
                let entry = self
                    .bosses
                    .entry(rb.id.clone())
                    .or_insert_with(|| LiveBossInstance {
                        boss_id: rb.id.clone(),
                        name: rb.name.clone(),
                        map_name: rb.map_name.clone(),
                        coord: rb.spawn_points[0],
                        kind: BossKind::Rare,
                        alive: false,
                        next_spawn_ms: now_ms,
                        damage_ledger: BossDamageLedger::default(),
                    });
                if !entry.alive && now_ms >= entry.next_spawn_ms {
                    let pt = rb.spawn_points[rng.gen_range(0..rb.spawn_points.len())];
                    entry.coord = pt;
                    entry.alive = true;
                    entry.damage_ledger = BossDamageLedger::default();
                    broadcasts.push(format_boss_spawn_announcement(
                        &rb.name,
                        &rb.map_name,
                        pt,
                        true,
                    ));
                    self.unsaved.bosses = true;
                }
            }
        }
        self.tick_mount_bosses(now_ms, rng, &mut broadcasts);

        broadcasts
    }
}
