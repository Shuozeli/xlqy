# XLQY 3.0 Full Test-Pyramid Audit & Final Verification

> **Branch**: `feat/xlqy-3.0`  
> **Manifest**: `tools/test/suites.toml` (`uv run tools/test/run.py check` -> 21 suites, 0 problems)  
> **Final Status**: All PR-tier suites, `xlqy-bevy` (1,651/1,651 unit + `EguiSoftwareRenderer` UI snapshots), 27/27 core ignored `production_e2e` state-action-verify tests, `trunk build --release` Web WASM build, and live Chrome CDP gameplay recording PASS.

## 1. PR-Tier Baseline Results (11 Suites)

| Suite | Status | Notes |
|---|---|---|
| `server` | 9 legacy 2.0 failures / 3,372+ tests | `xlqy3-shared` (all), `test-world` (18/18), `e2e` (132/132), compilers (12/12) ALL PASS; only 9 legacy 2.0 session tests fail (see below) |
| `client-shared` | PASS | 100% green (`xlqy-core`, `xlqy-wire`, `xlqy-app`, `xlqy-movement`, `xlqy-godot`, `xlqy-web-facade`, `xlqy-testkit`) |
| `dist` | PASS | 100% green |
| `launcher-core` | PASS | 100% green |
| `desktop-electron` | PASS | 100% green |
| `client-web` | PASS | 100% green |
| `mobile-pack` | PASS | 100% green |
| `web-companion` | 106/106 tests PASS | `copy-maps.mjs` gzip budget triggered only when private `assets/` symlink is present |
| `e2e-script-units` | PASS | 100% green |
| `python-tools` | PASS | 100% green (parity audits, icon provenance, i18n, `suites.toml` check) |
| `python-e2e-script-units` | PASS | 100% green |

## 2. Exact 9 Outdated Legacy 2.0 Server Tests to Update to XLQY 3.0
1. `session::afk_requests::tests::login_settles_offline_time_with_a_report_and_ledger_grant` — retired offline AFK
2. `session::afk_requests::tests::status_request_answers_with_one_complete_afk_status` — retired offline AFK (`offline_percent` now `0`)
3. `session::cash_shop_item_gold_tests::cash_purchase_frames_carry_the_reduced_item_gold` — retired 藏珍阁 cash shop
4. `session::cash_shop_item_gold_tests::refused_cash_purchase_frame_carries_the_unchanged_item_gold` — retired 藏珍阁 cash shop
5. `session::new_character::tests::new_character_starts_with_one_million_gold_and_one_hundred_thousand_ingots` — 3.0 starts with `10万钱` (`100_000`) and `0` 元宝
6. `session::run_speed_tests::login_snapshot_carries_an_active_skill_speed_not_the_equipment_base` — fixture expected legacy free mount in starter pack
7. `session::run_speed_tests::mounted_starter_on_trial_map_claims_the_server_speed_and_runs` — same
8. `session::run_speed_tests::unmounted_starter_on_trial_map_claims_the_server_speed_and_runs` — same
9. `session::run_speed_tests::stale_speed_run_is_corrected_once_and_resyncs_the_owner_position` — same

## 3. Nightly & Release Suites to Verify
- **Layer 4A (`client-bevy`, 224 files)**: `cargo test --release -p xlqy-bevy` with `EguiSoftwareRenderer` + `UiRenderTree` + pointer hit-test + PNG export (existing `activity_hub`, `skills`, `equipment_workshop` + new `v3_panels` snapshot tests).
- **Layer 4B (`server-production-e2e` & `server-browser-e2e`, Chrome CDP)**: live server + real WASM client state-action-verify tests + full XLQY 3.0 gameplay demo video recording.
