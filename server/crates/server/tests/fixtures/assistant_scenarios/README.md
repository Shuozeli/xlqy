# 仙侣助手 state-based scenarios

Each `<name>.scenario.json` declares a game state, starts the real assistant
and asserts what it does. The runner is
`src/session/assistant_scenarios.rs` (test-only, `#![cfg(test)]`); every file
here must have a row in its `scenarios!` table.

```sh
cd server
CARGO_INCREMENTAL=0 cargo test --release -p xlqy3-server --lib assistant_scenarios
# print the trace of passing scenarios too
XLQY_SCENARIO_TRACE=1 CARGO_INCREMENTAL=0 cargo test --release -p xlqy3-server --lib \
  assistant_scenarios::gather -- --nocapture --test-threads=1
```

## What is real

- The character comes from a test world (`test-world/tests/fixtures/*.world.json`
  or an inline `TestWorld`), validated and materialized by the same code that
  seeds browser worlds.
- The world loads the production catalogues (NPC templates, skills, items,
  gathering, drops, death scripts, pets, maps/passability, task IR). Only the
  scenario's map is created, without its source population: the declared
  `npcs` and `ground_items` are the whole visible world.
- Sessions are admitted with `admit_character_session` against a temporary
  SQLite save. Settings go through the ordinary `AssistantUpdateConfig` and
  `AssistantStart` commands.
- A controlled clock advances in `run.step_ms` steps. Each step runs the same
  callbacks as `world::tick_loop` (40 ms NPC frames, 1 Hz AI pass) and
  `ws::game_loop` (session channels, map broadcasts, basic-attack and skill
  deadlines, the 100 ms assistant poll, the 1 s effect tick). Combat damage,
  deaths, drops, gathering and medicine resolve through the server code, with
  its normal random rolls.

Not modelled: the source `Sleep`/screen-fade wall-clock timers (scripted
dialogue only) and the client renderer.

## Format

| field | meaning |
| --- | --- |
| `description` | one sentence: the state and the expected behaviour |
| `source` | original `Assistant.cpp:<lines>` citations (required) |
| `world` | `{ "fixture": "<file>.world.json" \| "inline": {TestWorld} \| "fresh": {"profession": "儒家", "female"?: bool, "trained_to_level"?: 80, "change_class_to"?: "释家"}, "character": "<character id>" }`; `fresh` builds a brand-new character through the real CreateChar onboarding (starter grant + default F1–F10 bar), `character` is then its name, and `state.location` is required; `change_class_to` uses a 转职丹 through its real script |
| `assistant` | the form: `combat`/`gather`/`mine`/`skin`/`pickup` (`{}` enables; `only_names` is the source 过滤 list), `attack_skills`/`support_skills` (`quick_slot`, `interval_ms`), `medicine`, `meditation`, `escape` (shared config types), `efficiency_seconds` (效率保护 on with this interval), `auto_open_package`, `auto_mount`, `auto_capture` (remake-only 自动捕捉); or `character_defaults: true` alone to start with the character's own stored config (a new character's first-open defaults) |
| `state` | `location`, `no_attack` (`empty_bar`: nothing on F1–F10; `empty_bar_while_running`: the same after 5 s; `rows_off`: every 攻击技能 row off, with `character_defaults`), `life_percent`/`mana_percent`/`thew_percent`, `bag`, `fill_bag` (`item`, optional `slots`; without `slots` every free slot), `npcs` (catalogue `name`, `x`, `y`, optional `label`, `life_percent`, `targets_player`, `targets_other_player`: name of the other player it already fights), `ground_items`, `other_players` (another character of the same world, admitted as a real session, with timed `resource_action` commands) |
| `run` | `duration_ms`, `step_ms` (default 20; must divide 40 and 100), `start` (default true; false only saves the settings) |
| `expect` | ordered list, see below |

Expectations (`"expect": ...`):

- `first_intent` `{intent, target?}`: the first decision intent (roam, chase,
  skill, resource, pickup, open package, counterattack stand).
- `eventually` `{event, after_ms?, within_ms?}`: matches after the previous
  `eventually` match.
- `never` `{event}`: matches nowhere in the trace.
- `start_rejected` `{reason}`: the control command was refused.
- `final` `{phase?, item?, item_at_least?, item_at_most?, life_gain_at_least?,
  life_gain_at_most?, mana_gain_at_least?, mana_gain_at_most?,
  saved_attacks?}`; a gain is the pool at the end minus the pool after the
  `state` overrides; `saved_attacks` lists the skill ids behind the switched-on
  attack rows, read back from the saved character.

Events (`"kind": ...`): `intent {intent, target?, detail?}`, `item_gained {item?}`,
`item_consumed {item}`, `npc_died {npc}`, `resource_finished {npc?}`,
`action_rejected {reason?}`, `phase {phase}`, `stopped {reason}`, `chat {contains}`.
Targets match an NPC/ground-item `label` or its catalogue name.

Unknown fields, catalogue names, items, maps, impassable positions, unbound
quick slots and duplicate labels fail the test before it runs.

## Adding a scenario

1. Find the behaviour in `~/projects/xlqy/xlqy2/GameClient/Src/Assistant.cpp`
   and cite the lines in `source`.
2. Reuse a world fixture (`assistant-hud`: taoist 90 with 道家/符术/001 on F1;
   `assistant-medicine-browser`: medicine items, pet and mount;
   `assistant-auto-open-matrix`: package and 40/41-entry bags;
   `resource-showcase`: six level-90 gatherers). Field positions outside the
   杭州城 city quad around (26912, 13712) are passable and roamable.
3. Use real catalogue names (`data/monsters/templates.json`); prefer
   expectations that do not depend on a random roll (a gather resolving, not
   which herb it yields).
4. Add a `scenarios!` row, run it with `XLQY_SCENARIO_TRACE=1` and read the
   trace before trusting a pass.
