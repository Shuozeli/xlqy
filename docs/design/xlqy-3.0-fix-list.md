# XLQY 3.0 fix list

Written 2026-12-21 from a code review of `feat/xlqy-3.0` at `ffa1529f`. We fix these together, one at a time. An item is done when its test failed before the fix and passes after it.

Direction (owner, 2026-12-21): **remove all locks and run the main game logic on one thread.** No fix may put work back behind a lock.

Status: `open`, `in progress`, `done`. "Checked" means the claim was confirmed by reading the code; "reported" means it comes from the review only.

## A. Can lose or corrupt player data

| # | Problem | Where | Fix | Test | Basis | Status |
|---|---|---|---|---|---|---|
| A1 | A 3.0 action writes an old copy of the player over the live one. Gold, items or health changed meanwhile are lost, or a traded item comes back. | `session/v3.rs` | Run the whole action on the live player, as one piece of work on the game thread (B2). | `session/v3_lost_update_tests.rs`: gold kept, traded item stays gone, 400 rewards against 400 repairs | checked | done |
| A2 | A refused teleport sets the 3.0 money back to its old value and can erase gold earned meanwhile. | `session/v3.rs`, refund branch | Give back the fee, not the old balance. | Reward during a refused teleport | checked | done |
| A3 | Two money balances (`player.gold` and the 3.0 record) were copied back and forth in 19 places. | `v3_service.rs`, `v3_store.rs` | The 3.0 record has no balance any more; prices are paid from `player.gold`. An older save loses the extra column. | `an_older_save_loses_its_copy_of_the_gold_and_keeps_the_bag`; the compiler refuses a second balance | checked | done |
| A4 | 3.0 data had two save paths with a thread each, so the player and the 3.0 bag could be saved at different moments, and an older 3.0 record could replace a newer one. | `v3_store.rs`, `storage_snapshot.rs`, `world.rs` | The 3.0 store and its thread are gone. The record is part of the character's save, in one transaction, and all saves of one turn leave together at its end. | `a_character_and_its_record_are_saved_together_or_not_at_all`, `the_saves_of_a_turn_wait_for_its_end`, `a_changed_record_is_saved_with_its_character` | checked | done |
| A5 | 3.0 data was stored under the character's name, not a fixed id. | `v3_store.rs`, `v3_player_state` | The record is a column of the character's own row (`characters.v3`), so it needs no id: it is renamed, deleted and restored with the character. Older saves are moved once (save schema 5; an older server refuses such a save). | `an_older_save_moves_its_records_into_the_characters`, `a_renamed_character_keeps_its_record_and_its_tower_results`, `whoever_takes_a_deleted_characters_name_starts_without_its_record` | checked | done |
| A6 | If reading a player's 3.0 record fails, the server makes an empty one and later saves it over the real one: the 3.0 bag and titles are lost. | `v3_service.rs` `ensure_player_record` | Read it before the player enters the world; refuse the login when that fails. | Login with an unreadable 3.0 store | checked | done |
| A7 | Every player's mailbox holds 512 messages and silently drops the rest. A burst on a crowded map loses events (deaths, drops); rewards and save results have the same limit. A map's own queue threw away half of itself at 8,192 events, and the send queue disconnected a player at 512 messages. | `world/mailboxes.rs`, `world.rs`, `ws.rs` | Nothing is dropped from the middle: all queues hold 32,768 messages, and a session that falls behind even that is disconnected and logs in again to a complete picture. | `a_burst_of_map_events_arrives_complete_in_order_and_soon`, `the_heartbeat_goes_on_while_the_map_floods`, `a_session_that_stopped_reading_is_disconnected_and_others_stay` | checked | done |

## W. Walking

Rule (owner, 2026-12-21): **nobody occupies a cell.** Players walk straight through standing NPCs, monsters and other players. Only walls and terrain block or bend a route.

| # | Problem | Fix | Test | Basis | Status |
|---|---|---|---|---|---|
| W1 | Routes were planned around standing characters. That needed a shared list of everyone's position, copied after every piece of world work and read under a map lock. It also trapped players beside 铁铺掌柜 in 杭州城 and made the assistant give up its route when someone stopped in the way. | Remove the rule and the list from the server and all clients. Route planning only reads the fixed map. | Routes pass through a standing NPC, monster and player, still not through walls; walk out past 铁铺掌柜 on the real map | checked | done |
| W2 | Some browser test scripts still checked the old rule (`client/test/assistant-*occupancy*`, `assistant-roam-same-cell-vacancy*`, `assistant-peer-motion`, `assistant-team-distant-four-role`). | Removed. What six other scripts borrowed from them now lives in `client/test/assistant_motion_tools.py`. That a distant teammate sees a run stop and start again is checked by server tests. | `client/test`: 1,420 passed. The scripts that need a browser and the original source were not run | checked | done |
| W3 | After any delay over 160 ms monsters and pets lost the time they missed, while the players' screens walked them on. The two then disagreed about where they stand. | Make every missed step. The limit was there for the world lock, which is gone. | `world/tests/npc_motion*`, `companion_control` (5 failed before) | checked | done |
| W4 | The server accepts every position a client reports, however far away (pull request 227, already on main, to stop players being pulled back after network hiccups). A changed client can jump anywhere on a map. | Keep hiccups harmless, refuse the impossible: allow the distance the player could have run since the last position, saved up for at most ten seconds. A refused player goes back to the last accepted position, not to the start of the run. | A delayed burst of positions is accepted; a jump across the map is not | checked | done |
| W5 | A run that claims an old speed (just after a slow effect ends) was refused without telling the client, which ran on. Every position it sent was then ignored until it was pulled back. | Start the run at the server's speed and tell the client that speed. | `a_run_with_a_stale_speed_goes_on_at_the_servers_speed` | checked | done |

## B. One game thread, no locks

Rule (owner, 2026-12-21): **all main game logic runs on one thread, and there are no locks around game data.** This is how Redis works. It replaces the earlier plan of one lock per player and per map.

- The game thread runs the world tick, every player's session and every command. Only one of them runs at a time, so nothing can change the world halfway through a piece of work.
- Other threads do the slow work: network traffic, saving, password checks and building a map's monsters. They never touch the world. They get what they need, and hand back a result.
- **The game thread never waits for input or output** (owner, 2026-12-21): no files, no database, no blocking wait for an answer from another thread, no full queue it has to wait for. A worker does it and hands the result in as input. What a command needs is loaded before the command runs, for example a player's data before that player enters the world. Reading files while the server starts is fine: the game thread does not run yet.
- A piece of game work never waits while it uses the world. The compiler checks this: the access handle cannot be kept across an `await`.
- Using the world from another thread is a bug and stops with an error instead of reading half-changed data.

Work that waits (for a save, for a map) must read the player again afterwards. One thread does not fix that by itself: A1 comes from keeping an old copy across a wait.

**The game thread is an event loop** (owner, 2026-12-22, passed on by the session that reviewed `dec80726`). It reads and changes the game, one turn at a time. Heavy computing goes to other threads, like IO does:

- What pauses is the one event, never the thread. An event may be step one, a result from a worker, step two. Each step is a whole turn; other events run in between. A turn itself still never waits.
- A worker gets fixed shared data or a small copy of its input. It never sees the world and changes nothing; it returns a result.
- Step two reads the game again and checks that the result still fits. Nothing is copied from step one into the character. Payment and goods change together, in one step.
- The workers are a fixed number of threads with a limited queue. A failed, late or refused job also has a result, so nobody waits forever.
- A command of a player waits behind that player's paused command. Walking is the exception: a new move, stop or attack cancels the old route. Other players never wait.
- Only expensive work moves. Handing a tiny calculation over costs more than doing it.

| # | Step | Test | Status |
|---|---|---|---|
| B1 | Start the game thread. Move the tick, the sessions and the web routes that touch the world onto it. | Every piece of world work reports the same thread; network traffic does not | done |
| B2 | 3.0 actions run as one piece of work on the live player, without the lock manager. This also fixes A1 and A2. | The three lost-gold tests | done |
| B3 | Delete the lock manager and the per-map table; a map is built once even when several players enter together. | Many players enter an empty map at once | done |
| B4 | Replace the world lock with access that only works on the game thread. | Access from another thread is refused; access across an `await` does not compile | done |
| B5 | The game thread never waits for IO: the 3.0 store (player record, tower week, weekly settlement, rename, full queue), the player log (page, first number, old entries, rename) and the server's own log output. This also fixes A6. | `game_thread.rs`: a blocking call on the game thread is refused. `session/v3_record_tests.rs`: a slow database does not delay the game. `game_thread_ratchet.rs`: new waiting code outside the reviewed files fails the build | done |
| B6 | Remove the lock around the 3.0 service and the other small locks in game data. | `game_thread_ratchet.rs`: a new lock in game code fails the build | done |
| B7 | Remove the per-character wait during saves: change the player in memory, save in the background. | Stop between a change and its save; another player's change during a save | done |
| B7a | Found on the way: a save that was still waiting when a character was renamed or deleted could write the old name back. Renames now go through the same queue, and a deletion waits for it. | `storage_snapshot.rs`: a save queued before a rename does not bring the old name back | done |
| B7b | Found on the way: the game asked storage which names are taken, so a script waited for it, and two players could take one name at the same moment. The list is now in memory. | `character_names.rs` | done |
| B7c | Found on the way: after B7 a player was told "trade completed" before the save was on disk, so a crash right then undid it. The game still does not wait. Only the messages to the players of a shared change (trade, friends, stall, rename, team) wait until it is saved. | `production_e2e`: the trade and friend tests, which kill the server; `storage_request_tests.rs` | done |
| B7d | A handler never pauses: one handler is one turn from start to end. A handler that waits stops the tests. Removed: the character locks, the script gate, the kill-in-progress mark. A page that needs storage (tower ranking, transaction log) is answered in a later turn. | `world_job/turn.rs`, `storage_request_tests.rs` | done |
| B8 | Load test before and after: many players on one map. | `assistant_crowd_soak_e2e.rs`; results below | done |
| B9 | The game thread is now the limit: one core. About a quarter of its work was sending: every event on a map was copied, checked and encoded again for each player who sees it. Now the players share one event, encoded once. With 100 fighting players the game thread needs 47% of a core instead of 62%, and 99% of answers come within 40 ms instead of 489 ms (one run each, on a busy Mac; with 50 players the difference is within the noise). Handlers that write the character as JSON to see whether it changed cost 2% of a core and stay. | `everyone_on_the_map_gets_the_same_event_encoded_once`, `an_event_is_shared_unless_it_means_something_else_to_the_viewer`, profile of 100 players | done |

B8 results (2026-12-22, Apple silicon, 30 seconds, everybody fights on one map; "answer" is the time from a ping to its answer):

| Players | Build | Half the answers within | 99% within | Longest | Game thread, % of one core |
|---|---|---|---|---|---|
| 50 | with the world lock (`ffa1529f`) | 2 ms | 39 ms | 58 ms | - |
| 50 | one game thread | 4 ms | 59 ms | 82 ms | 30 |
| 100 | with the world lock | 5 ms | 174 ms | 385 ms | - |
| 100 | one game thread | 2 to 13 ms | 191 to 222 ms | 300 to 827 ms | 61 |

Both builds are about equal here; the numbers change from run to run. The old build could use several cores when it was overloaded. The new one cannot: past one full core, everybody waits. Not yet measured on a small Linux host like the live one. Runs on this Mac's slow cores were not usable, because another program was using them.

## F. After the review of `dec80726`

Reported by a second session that only read the code; checked against `bf05ddc1`. Order: F2, F3, F1, F4, F5, F6, F7.

| # | Problem | Fix | Test | Basis | Status |
|---|---|---|---|---|---|
| F1 | Route planning runs on the game thread: three places in `assistant.rs`, one each in `session.rs`, `session/assistant_exchange`, `world/npc_navigation/update.rs` and `ws/resource_requests.rs`. A route across a map took up to 26 ms in the reviewer's measurement of the client's version. | A general pool of workers for heavy computing, as described in "The game thread is an event loop"; route planning is its first user. A character or monster has one open request, the newest. "Not ready" is never treated as "no route". | Slow, failed, late and refused jobs: the game answers, old results change nothing. A route planned on the game thread stops the tests. Helper, monsters and pets behave as before. | checked | done: `workers.rs` (2 threads, limits in `data/operations/workers.json`), `world/worker_steps.rs`, `world/route_planning.rs`. No route is planned on the game thread, not even a short one: how long a search takes cannot be told before. Found on the way: an attack called off while its next swing waited still hit |
| F2 | A player can be told that something succeeded although it was not saved: a failed save is ignored, and after two seconds the answer goes out anyway. With a full disk everybody plays on and loses everything at the next start. | Fail early: the first save that fails stops the server. Nothing is tried again, nobody comes in or does anything any more, everybody reads why and is disconnected, the log names the character and the step, and the process ends with an error. Storage stays at the last good save. | A refused, a broken and an endless write; a held database; over real sockets and with the real server | checked | done: `storage_snapshot/saver.rs`, `session/saves_gate.rs`, `runtime.rs`, limits in `data/operations/saving.json` (a write may take 15 s). The saver keeps one connection while saves come, and closes the save after 10 s without one (`db/save_file.rs`): each batch is in the save itself and on the disk before anybody hears of it, and the log beside it is empty again, so a copy of the save alone is whole. Nobody may put another file in its place while the server runs. A server whose database cannot be written does not start. The first version tried again and disconnected after 30 s; it is replaced |
| F3 | Only shared changes, renames and restores wait for their save before the player hears of success. | The same for 藏珍阁, enhancing, enchanting, the pet draw, mail and rewards, and deleting a character. | Stop the server between answer and save, for each | checked | done: also boxes, quest rewards, selling, recycling, crafting and guild money. Everything a client command changes was already saved at once; its answer now waits for that save. Deleting a character always waited |
| F4 | All characters of a batch are saved in one transaction. One row that cannot be written keeps everybody else's from being saved, again and again. | This is a database: one bad row is an error of the whole server, not of one player. It stops the server (F2) instead of being tried again and again, and mistakes that can be seen without writing (no account, no name) are found when the save is queued. | One character that cannot be written: nobody is saved, nobody hears of success | checked | done: `storage_snapshot/batch.rs`, `db/saves.rs`. A batch is one transaction. The first version saved the others without the bad one; it is replaced |
| F5 | Characters, guilds and the reward ledger are three transactions. A crash between them can take the money for a guild that does not exist. | One transaction. | Stop between the parts | checked | done: one transaction; a guild row that storage refuses also keeps back the money paid for it |
| F6 | At shutdown the last save is tried once, and an error that was made good long ago is still reported. | There are no old errors any more: the first one stops the server. A last save that fails ends the server with an error. | A normal stop, and one whose last save fails | reported | done: `SnapshotSink::finish` |
| F7 | The load test ran on a Mac only. | Run it on a small Linux machine that is not the live server, before and after F1. | Numbers in this document | checked | done: see "Load test on Linux" below. An 8-core home machine whose server got two cores, not a real small host |
| F8 | `GET /path` planned a route for anybody, without a login or a limit, in the queue the monsters and the helper use. | Remove it: no client uses it. A client may have 8 routes open and all clients together 256 of the 4,096 places (`data/operations/workers.json`), so the game always finds room. | A client that asks too much is refused, the game's own question is not | checked | done |
| F9 | A client's `PathRequest` held up its session for up to two seconds: a stop or an attack sent after it had to wait. | The answer comes later, when a worker has it, and carries the number the client gave it. The client ignores a number it no longer waits for; the server answers each, because a client may need several at once. | Over a real socket: with all workers busy, a player who asked for two routes sits down at once | checked | done |
| F10 | The list of answers that wait for their save (F3) had gaps: the step of a quest after a fade, dissolving a guild. Found on the way: daily quests handed in and materials sold, points spent, portals and world chat that cost money, and everything a timer ends (crafting, using an item, digging). | Decide it for every command, without an "anything else": a new command does not compile until somebody decides. | `answer_after_save_tests.rs`, with a storage another program holds | checked | done: `session/saves_gate.rs`; the reasons stand beside the commands |
| F11 | Found by F7: the server let a small frame wait until the client had confirmed the one before, on Linux up to 40 ms. | Send at once (`TCP_NODELAY`). | `a_connection_sends_small_frames_at_once` | checked | done: `ws.rs` |

### Load test on Linux

2026-12-22, `assistant_crowd_soak_e2e.rs`: the server on two cores, the players on six others, 90 seconds, everybody fights on one map. Three runs of each build in turn; the table has the lowest and the highest.

| Players | Build | Half the answers within | 99% within | Longest | Game thread, % of one core |
|---|---|---|---|---|---|
| 50 | before F1 (`2423a077`) | 1 to 2 ms | 53 to 80 ms | 70 to 118 ms | 44 to 46 |
| 50 | F1 (`f3edeabf`) | 1 to 2 ms | 55 to 63 ms | 88 to 98 ms | 41 to 45 |
| 50 | F1 to F11 | 1 ms | 22 to 49 ms | 61 to 110 ms | 42 to 44 |
| 100 | before F1 | 22 to 41 ms | 210 to 399 ms | 344 to 585 ms | 81 to 83 |
| 100 | F1 | 15 to 42 ms | 215 to 308 ms | 281 to 483 ms | 77 to 83 |
| 100 | F1 to F11 | 14 to 22 ms | 305 to 445 ms | 432 to 694 ms | 77 to 78 |

How long a route waited for a worker (F1 to F11, two threads):

| Players | Routes a minute | Half within | 99% within | Longest | Late or refused |
|---|---|---|---|---|---|
| 50 | about 1,900 | 0.1 ms | 3 to 5 ms | 6 to 11 ms | 0 |
| 100 | about 4,000 | 0.3 to 0.6 ms | 9 to 10 ms | 15 to 22 ms | 0 |

With 50 players most answers come sooner than before. With 100 the slowest answers are not better, perhaps worse; three runs that differ this much do not tell. Two cores are full then: the game thread needs about 80% of one, and sending to 100 players the other. About 100 players who fight on one map are the limit of such a machine.

## C. Security and personal data

| # | Problem | Fix | Test | Basis | Status |
|---|---|---|---|---|---|
| C1 | The web login and registration have no limit on password guesses. | Use the limit the in-game login already has. | Guess until blocked | checked | done |
| C2 | A successful web login sends back the QQ number. | Do not send it. | Response has no QQ | checked | done |
| C3 | Login addresses are kept without an end date and written to the log. | Keep an address for 30 days after its last use (owner, 2026-12-22), and never write it to the log. | Old rows are deleted when the server starts, younger ones stay | checked | done: `login_addresses.rs`, `data/operations/login_addresses.json`; the server deletes at the start and then once an hour. Copies of the save made before keep their addresses as long as the copy exists |

## D. Before merging into main

| # | Problem | Basis | Status |
|---|---|---|---|
| D1 | 22 of the 103 commits repeat pull requests already on main; 138 files conflict. Main is merged up to #241, in two steps. | checked | done |
| D2 | The phone client is an older copy of main's and does not compile (`SkillCursor` is missing `locked_target_id`). It is main's now, with the two changes 3.0 needs, and its tests pass. | checked | done |
| D3 | 3.0 still used the old network protocol. The server and every client now speak main's `rk1`. | checked | done |
| D4 | No switch for 3.0: every player would get it. A 3.0 server now refuses a save made before 3.0 that holds characters, and does not change it; `--upgrade-save` converts it on purpose. The offline desktop game keeps its 3.0 save in a file of its own. | checked | done |
| D5 | Login screen contains network code and fixed server addresses. | checked | done: the form is part of the session state, the platform sends it, and the address is the one of the configured game server; there is none in the program. |
| D6 | Files too large: `v3_service.rs` 4,138 lines, bag screen 2,002, and others. | checked | done: the server and client files are split by topic and within the size limits again. The phone client is over the limit on main too and is not part of this. |
| D7 | Game data in `data/v3` reloads by itself, which main dropped. It is now read once at start, so it needs no lock. | checked | done |
| D8 | 49 item icons have no image file in the repo; the title art script can fall back to Apple fonts. | checked | done. The pictures stay out of the repo on purpose (`assets/` never goes in). All 38 icons the game names exist in the art folder, and a server test, which the release check runs against the package it ships, fails when one is missing. The title art script uses only the two open fonts, checked by hash; drawing the art again gives the same bytes, so no Apple font was ever in it. |
| D9 | English was missing in all 3.0 panels and about 840 texts, and over 300 exceptions had been added to the text checks. Every shown text has English now. Item, pet and map names stay Chinese inside the game and are translated only where they are shown: some counts had looked items up by a translated name and told an English player they had none. | checked | done |
| D10 | 41 server tests failed on `ffa1529f`. The game was wrong in 17: monster steps lost after a delay (5, W3), positions (5, W4), run speed (1, W5), crowded maps (2, A7), and the 魔魄 exchange (4), which was closed although its dungeons still charge entry. The tests were outdated in 24: assistant scenarios (19), database version (2), old saves (1), offline play (1), tower gold (1). | checked | done |
| D11 | The shop test on a real server (`production_cash_shop_menu_and_transactions_are_typed`) expected the old category menu. 3.0 opens the 藏珍阁 as one gold price list. Rewritten: list, purchase, a purchase that is too dear, no selling back. | checked | done |
| D12 | `tools/check_engine_boundary.py` fails: the server uses a newer engine commit than the clients, which still understand each other, because the newer framing is negotiated. Since D1 all use one commit. `world.rs` also named the session layer; that is fixed. | checked | done |
| D13 | On 2026-12-19 the 31 window pictures with an English version were enlarged (4 times, some 2.56 times) in the local art folder; for 11 of them only the English picture was. The declaration of the English pictures (`data/i18n/images/en.json`) and four client tests describe the original art. | the four art tests pass with both sets in place | done: both sets are in the package and a player swaps them in 系统设置 → 界面图片 (owner, 2026-12-22). The original is the default. `tools/art_sets.py` puts the enlarged pictures under `assets/hd/`; without that folder there is no choice. The enlarged pictures are WebP: `docs/web-on-demand-assets.md` 3.9. All skills, actors, players and mounts with new art are in the set. The graphics card gets the world pictures as BC7 blocks, always in the full size (owner, 2026-12-23), and the map is loaded as the player walks (3.10): 208 MB instead of 739 in 杭州城, the original takes 111 |
| D14 | `tools/client_features/check.py` fails: 24 desktop actions are in no entry of the client feature list, 20 of them `V3Action`. The phone has none of the `V3Action` ones. | checked | done: the owner chose to bring the phone to 3.0 (2026-12-24). The phone has the pages of 3.0, every action is in the list, and the check passes. |
| D15 | The enlarged pictures had jagged edges: they are four times the size they are drawn at, and `bevy_egui` ignores the request for smaller levels (`mipmap_mode`), so most pixels were skipped. | a test that a loaded picture has every smaller level; the art switch browser test | done: `client/src/screen_ui/texture_mips.rs` adds the levels |
| D16 | The enlarged set had no map pictures, so most of the screen looked the same with both sets. | the art switch browser test: map pictures of the enlarged set are fetched and nothing moves | done for the maps (`tiles`, `img`): map objects and the preloading follow the switch, `tools/art_sets.py` takes the two folders. People and animals: D18 |
| D17 | On an iPad the game stood at 正在登录服务器 for ever and never contacted the server: before a login the web client reads the browser's storage (IndexedDB), and there it never answered. The code on main is the same. | a browser test in which the storage never answers | done: opening waits 3 s, the remembered catalogue 2 s, one file 5 s; after that the client goes on over the network |
| D18 | With the enlarged set the people of a town were still the original pictures. An actor sheet is mostly empty space, so a sheet of twice the size would take four times the memory. | tests of the cut cells; the art switch browser test: people are drawn from enlarged sheets and stand where they stood | done for the people and animals of 杭州城 (170 sheets): each cell is cut to what its frames draw on, and the whole set takes less than half the memory of the originals. Players, mounts, pets and the other maps still have only the original pictures |

## E. Unfinished features: finish or cut

| # | Feature | Basis | Status |
|---|---|---|---|
| E1 | Weekly tower rewards never run. There is one week now (Monday 00:00 to Sunday 24:00, server time) and one ranking, kept in memory and fed by every cleared or swept floor. The week's end mails the chest and 3.0's prize for ranks 1 to 50, and the first ten get their 7-day title. | checked | done |
| E2 | New daily quests could not be claimed: nothing in the game called that code. 3.0's three daily and two weekly quests are goals of the 活动任务 system now (`data/afk/activity_tasks.json`): they start by themselves, count on the server, show in the task log and pay by themselves. Materials are handed in under 今日日常 of the 活动大使. The second, unused claim code is gone. | checked | done |
| E3 | 灵泉露 cannot be used. 3.0 put its rewards into a bag of its own, which no service reads. Everything the item catalogue knows now moves on into the ordinary bag within a second (ten places stay free, the rest waits). A 单宠灵泉露 gives the chosen pet one day of the existing 灵泉; 3.0's second timer, which healed nothing, is gone. | checked | done |
| E4 | Mounts with special attributes cannot be upgraded. A boss gave its mount as a gem, so it could not even be ridden. It is a mount now, is put on by the ordinary rules (level, class) and keeps its attributes through every tier; a pet or mount that is replaced goes back whole. | checked | done |
| E5 | 灵兽谷 and 御风台 gave the old rewards. They pay 3.0's now (`data/dungeons/trials.json` is the only place): a 25% chance of a 天兽令 from floor 10 of 灵兽谷, 60,000 钱 a run. Opening a run costs 40,000 钱 (通天塔 50,000), paid by whoever opens it; joining is free. | checked | done |
| E6 | 凡器 to 神器 upgrade is in the design, but its table is empty. It was closed on purpose during the 3.0 work: a piece keeps the tier it dropped with. The design says so now, and the unreachable code, the empty tables and 神器碎片 (every amount was 0) are gone. | checked | done (cut) |
| E7 | New characters still get the old gear and mount. That is intended: a plain level 50 set and the base mount of the class, not the old maxed ones, switched on during the 3.0 work. The design and the starter pack document said otherwise and are corrected. Two switches in `data/v3/economy.json` turn them off. | checked | done (kept) |
| E8 | The "200 of 200 passed" report only checks that the videos move, not that the features work. The three pages that called every feature "accepted" are gone. `docs/design/xlqy-3.0-test-status.md` names the automatic tests behind each feature and says what is still untested; a test checks that the named tests exist. | checked | done |
| E9 | The offline desktop game cannot create an account: registering in the game is refused and a login needs an account made on the website. The login screen registers with the server it plays on; the offline game no longer asks for a QQ number there, and the refusals name the button instead of the website. | checked | done |
| E10 | A first tower clear of the week paid 15,000 a floor whatever the settings said, and never the gems and 天兽令 listed for floors 5 to 30. It now pays what `data/v3/dungeons_dailies.json` says. | checked | done |
| E11 | 3.0 equipment could not be worn: a drop with attributes could only be enchanted, sold or recycled, and its attributes were only text. A drop is a real piece for its finder's class now, and 穿戴 in the bag menu puts it on. Attributes, 24 h enchantments and the special attributes of a mount count, up to the limits in `perk_caps` of `data/v3/equipment_rules.json`. Worn and ordinary pieces can be enchanted too. The client had offered enchantments the server does not know; a test compares its list with the rules. | checked | done |
| E12 | The better drops of blue and red elites in 华中 were never used: every kill there dropped like a normal monster. The reward now carries the monster's class; a boss drops like a red elite. | checked | done |
| E13 | Most effects of the mythic pets did nothing but raise the combat-power number. All of them work now while the pet is alive (`data/v3/pets_gacha.json`): boss damage in the hit itself, a certain critical hit every so many hits, a splash on up to four monsters around the target, lifesteal, damage reduction, elements, shorter cooldowns, mana every second, all stats, speed, more money from recycled drops, and 寒月庇护, which also works in 华中 and starts a session at rest. Boss damage, critical hits, splash, lifesteal and 寒月庇护 are for fights with monsters, not between players. | checked | done |
| E14 | Seven materials 3.0 asks for had no source, so no enchantment and not the daily ore quest could be done: 妖骨, 血兽皮, 厚甲片, 五行精华, 灵羽, 一级矿藏 and 三级灵石 (血灵食 comes only from 武夷山秘道). A kill in 华东 now leaves one of the five monster materials with a chance of 25% (`mob_material_chance`), and the veins give the ore they are named after. | checked | done |
| E15 | Two rewards had no use. 升级宝石 was for the closed tier upgrade (E6), and 洗练石 for the removed refining. The tower and the goals pay 精致升级宝石 in the same number, the daily panel pays it instead of 洗练石; 欧冶子 takes them for gear and mounts. | checked | done |
| E16 | The 秘境卷轴 took the fee for 灵兽谷, 御风台 and 通天塔 and put the player on 天乾, 地兑 or 小比武场, where no dungeon is. It opens the dungeon's page now; the fee is taken when a run opens. | checked | done |
| E17 | The in-game guide, the website, the player guide and the text companion still described the game before 3.0: 仙币 and 元宝, 洗练, forging from fragments, offline rewards. All of them describe 3.0 now. The original quest dialogues still say 仙币: they are the original texts, and some are compared word for word. | checked | done |
| E18 | 修器包 could be crafted but did nothing: since repairs cost 钱, no repair used one. An item at half durability or below spends its matching kit now instead of 钱 (`kit_max_wear_percent` in `data/v3/economy_cycle.json`). | checked | done |
| E19 | 法器 gave 1,000 钱 and 1 元神 from the ordinary bag but 500 and 3 from the 3.0 bag. Both give 500 钱 and 1 元神. | checked | done |
| E20 | The achievement 洗练传说 could not be reached any more: it asked for a 洗练 attribute. It is gone. | checked | done |
| E21 | The workshop listed gems as if they were equipment: the client counted the item kinds up to 9 as wearable, and 9 is the gem. Enhancing one was always refused and cost nothing. Only equipment, mounts and pets are listed now, and the server refuses everything else by kind. | checked | done |
| E22 | A skill that needs a target, used without one, still played its cast: the hero stood in the cast pose until the server refused, and for two seconds when the refusal arrived within the same frame. The original says 需要施法目标 and does nothing. So does the desktop client now, for right click, F1–F10 and the skill bar, also when the target is too far or the cost cannot be paid. A right click with one of F1–F6 selected then takes the next of them that can be cast, and does nothing only when none can. | reproduced by tests | done |
| E23 | 离线托管 was only half removed: the shop had stopped selling its items, but both exit menus still offered it, the server still kept such characters playing, and bags still held items for it. It is gone completely: no button, no command, remaining time is void, and 托管丹, 离线托管丹 and 离线托管符 say so when used and stay in the bag. The wire numbers stay reserved. A character without a connection stays in the world only while a newer login takes it over (at most 60 seconds). The unused settlement code of 离线挂机 went with it. | reported by the owner | done |
| E24 | A login that took back its own character, waiting after a takeover, wrote back the copy its actor had handed over a moment before. What others had changed in between (a trade, money, a hit) was lost. It now takes the world's copy and revision. | code review | done |
| E25 | A server that stopped saved only characters with a connection. One that waited for its newer login (at most 60 seconds after a takeover) went back to its last save. It is now saved and released too, also by the checkpoint of the phone's own server. | code review | done |
| E26 | Nobody watched the world tick. Had it panicked, or one of its helpers, the server would have gone on with monsters, timers and routes standing still. It now saves everybody and stops with an error, so that it is started again. | code review | done |
| E27 | A cleared floor or trial, reward mail, money from a stall and the second step of a command were told to the player before they were in storage, unlike commands and timers. They wait for their save now; fighting does not. | code review | done |
| E28 | One read from the browser's storage that took over 5 seconds turned that storage off until the page was loaded again, and everything came over the network. Such a file alone comes from the network now; the storage is given up only when it stays silent three times in a row (5, 2 and 1 seconds). | code review | done |
| E29 | A pet sent somewhere with Shift and then into a fight before its route was planned stood still for up to 10 seconds after the fight. The fight ends the wait now. | code review | done |
| E30 | A skill found no target when the monster under the cursor stood on dropped loot or on a corpse: the loot was taken as the target, and the game said 需要施法目标. The aim of a skill skips loot and corpses now. | test game | done |
| E31 | After a wedding outfit was taken off, its look stayed, and with it the slow walk and the refusal to ride. The look follows the clothes now; only a transformation covers them. | test game | done |
| E32 | The workshop opened from a bag item lay under the bag, and a click on 自动冲星 picked up an item from the bag behind it. A sheet that is opened, asked for or pressed comes to the front now. | test game | done |
| E33 | The workshop of the desktop showed numbers of its own: wrong success rates and stars lost, no 钱 and no 元神 for enhancing, and pets and mounts in the bag were not in its list. The table of what 回收 pays was wrong too (法器 1,000 钱 instead of 500, 宝器 3,000 钱 and 5 元神 instead of 4,000 and 10). The numbers are in one place for all clients now, and tests compare them with the rules of the server. | found while building the phone pages | done |
| E34 | Phone: talking to 欧冶子 took the worn weapon off and put it in the old craft box, which the new page does not show. The 3.0 workshop works on the item where it is, so nothing is moved any more. | found by the phone tests | done |
| E35 | Phone: the first change made in 仙侣助手 was lost. The shared window was opened together with that change, and its opening fetched the settings again, over the change. The settings are fetched when the sheet opens now, and a change made before the answer waits for it. | found by the phone tests | done |
| E36 | A flying skill never hit a monster the hero stood on, because the first part of a flight was not tested. 仙侣助手 walks onto the monster while it waits for a skill, and then shot past it for ever. An object aimed at one target hits from the caster on now; fans and circles keep the gap. Found by the phone tests, but it is the same on the desktop. | server tests at 0 to 128 px; phone suite 11 | done |
| E37 | The day of a character changed with its next full online minute. A daily loop handed in before that did not count, and for a character of yesterday it was erased. The date is checked every second now. | `day_change`; phone suite 14 | done |
| E38 | Nobody could register on the phone. Since 3.0 an account comes from the account service of the server, and the phone still sent the old message, so 联网版 and 单机版 both stayed at the login page for a new player. The phone has the desktop's form now, without the QQ number in 单机版. | `account_service`; phone suites 02 and 18 | done |
| E39 | The workshop of the phone has eleven tabs under each other, more than a phone screen is high: 制造, 回收 and 说明 could not be reached. More than seven tabs stand in two columns now. The headless run did not see it because it could tap below the edge of the screen; it can no longer. | phone suites 05 and 08 | done |
| E40 | Android reports one press of Back twice, as a key and as a request. Only two reports in the same frame counted as one, so now and then one press acted twice: from the character page it went to the login page and closed the app. The two belong together by source and time now. Probably the same in 2.0. | phone suites 12 and 23 | done |
| E41 | The phone showed no 3.0 title: nothing over the heads, no ring, no burst, no preview in 称号殿. The feature list called it "same" with a note. Both clients work out the look in one module now. | phone suite 24; compared frame by frame on the emulator | done |
| E42 | Players already on a map did not see the title of someone who entered: the map was told before the title was worked out. The same for a first title from a gift code or a pill. | `v3_record_tests`, phone suite 24 | done |
| E43 | A first title won by a kill, the tower or the workshop is worn at once, but the head shows it only after the next 3.0 request. A title of 7 days keeps its look and its bonus until then as well. | found by reading `v3_service/kills.rs` and `titles.rs` | open |
| E44 | The phone showed none of the desktop's light around good pieces, and nothing when the combat power changed. | the owner's report about the title effects; compared with `client/src/screen_ui` | done: both are drawn on the phone from the rules of the desktop (`slot_aura/grade.rs`, `cp_hud/change.rs`) |
| E45 | A tap on a stall in the world of the phone asked for the goods and never showed them. The window opens with the answer now, as on the desktop. The test before had called the command instead of tapping. | phone suite 29 | done |
| E46 | 放弃 was offered for goals that run by themselves, on both clients, and the server always refused with 任务状态已变化. It is offered only for what can be given up. | `can_give_up` test, phone suite 27 | done |
| E47 | A task of the day given up in 活动 stayed 已选 on the open page: the server sent the task log and not the page. | `abandoning_an_activity_task_from_the_task_log_removes_it`, phone suite 27 | done |
| E48 | A change of one rule of 自动回收 on the phone cleared the others for a character that had never set them: it started from the empty rules of the server and not from the ones on the page. | phone suite 26 | done |
| E49 | A tap on 日常 of the phone's main screen folded the list only when something else changed. | phone suite 30 | done |
| E50 | The phone took the second report of one press of Back for a new press when it came late (over 0.4 s) or after the next press, and closed the app. | phone suites 12 and 23 on the emulator | done |
| E51 | The phone showed the results of 万兽仙坛 as a list. It turns the desktop's wheel now. | phone suite 24 | done |
| E52 | 通天塔 used the monsters' own numbers: a new character died on floor 1 and nobody came past floor 9. Life, attack and defence follow the floor now, and element attack is the same share for all. | play simulator `tower` | done |
| E53 | 强化 cost a main player 300 days for a set of +8 and over twenty years for +12. 3.0 has its own table: about a month and about half a year. | play simulator, exact calculation | done |

## Decisions for the owner

1. Does 3.0 replace the current game or run as a separate one? This settles what happens to old saves and 元宝.
2. Should registration require a QQ number?
3. For each item in E: finish it or cut it?
4. (Answered 2026-12-24: the phone gets 3.0 too, D14.)

## Order

B1 and B2 (which fix A1 and A2), B3 to B5 (which fixes A6), B6 to B8, A7, A3 to A5, C1 and C2, D, E.
