#!/usr/bin/env bash
set -euo pipefail
# Browser E2E: Docker headless Chromium (docs/e2e-headless-chrome.md).
xlqy_e2e_chrome="$(cd "$(dirname "$0")/../.." && pwd)/tools/e2e/headless-chrome.sh"
xlqy_cdp_url="${XLQY_CDP_URL:-http://127.0.0.1:9223}"

: "${XLQY_GAME_URL:?set XLQY_GAME_URL to the isolated exchange runtime route}"
: "${XLQY_SIMULATION_URL:?set XLQY_SIMULATION_URL to the debug simulation HTTP origin}"
: "${XLQY_ACCOUNT:?set XLQY_ACCOUNT to the seeded exchange account}"
: "${XLQY_PASSWORD:?set XLQY_PASSWORD to the seeded exchange password}"
: "${XLQY_SERVER_LOG:?set XLQY_SERVER_LOG to the isolated server tracing log}"
if [[ ! -f $XLQY_SERVER_LOG ]]; then
  echo "isolated server tracing log is missing: ${XLQY_SERVER_LOG}" >&2
  exit 1
fi

if [[ ! $XLQY_GAME_URL =~ ^(https?://[^/]+) ]]; then
  echo 'XLQY_GAME_URL must be an absolute HTTP(S) URL' >&2
  exit 1
fi
game_origin=${BASH_REMATCH[1]}
# A TCP probe or an Upgrade without Origin can return 101 while the actual
# browser is rejected with 403. Fail before the expensive WASM/map readiness
# wait unless the server accepts precisely this page's browser Origin.
ws_handshake_status=$(curl --http1.1 --connect-timeout 5 --max-time 2 \
  -sS -o /dev/null -w '%{http_code}' \
  -H 'Connection: Upgrade' -H 'Upgrade: websocket' \
  -H 'Sec-WebSocket-Version: 13' \
  -H 'Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==' \
  -H "Origin: ${game_origin}" \
  "${XLQY_SIMULATION_URL%/}/ws" 2>/dev/null || true)
if [[ $ws_handshake_status != 101 ]]; then
  echo "WebSocket Origin preflight failed: expected 101 for ${game_origin}, got ${ws_handshake_status:-no response}" >&2
  exit 1
fi

output_dir=${XLQY_BROWSER_OUTPUT:-artifacts/assistant-exchange-pwright/latest}
if [[ $output_dir != /* ]]; then
  output_dir="$PWD/$output_dir"
fi
state_root="$output_dir/pwright-state-$$"
mkdir -p "$state_root"

pw() {
  (cd "$state_root" && pwright --cdp "$xlqy_cdp_url" "$@")
}

value() {
  pw eval "$1" | jq -r .
}

wait_for() {
  pw wait-until "$1" --timeout "${XLQY_READY_TIMEOUT_MS:-180000}" >/dev/null
}

point() {
  local semantic_id=$1
  value "(() => {
    const node = (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
      .find(entry => entry.id === '${semantic_id}');
    if (!node?.visible || !node.rect) throw new Error('missing ${semantic_id}');
    if (node.interaction === 'disabled') throw new Error('disabled ${semantic_id}');
    const canvas = document.querySelector('#game').getBoundingClientRect();
    const scale = Math.min(canvas.width / 800, canvas.height / 600);
    return [
      Math.round(canvas.left + (canvas.width - 800 * scale) / 2
        + (node.rect.x + node.rect.width / 2) / 100 * scale),
      Math.round(canvas.top + (canvas.height - 600 * scale) / 2
        + (node.rect.y + node.rect.height / 2) / 100 * scale),
    ];
  })()"
}

click_semantic() {
  local semantic_id=$1
  local coordinates
  coordinates=$(point "$semantic_id")
  pw hover-at "$(jq -r '.[0]' <<<"$coordinates")" "$(jq -r '.[1]' <<<"$coordinates")" >/dev/null
  pw click-at "$(jq -r '.[0]' <<<"$coordinates")" "$(jq -r '.[1]' <<<"$coordinates")" >/dev/null
}

player_url() {
  local character=$1
  local separator='?'
  if [[ $XLQY_GAME_URL == *\?* ]]; then
    separator='&'
  fi
  printf '%s%saccount=%s&password=%s&char=%s&debug-simulation=1' \
    "$XLQY_GAME_URL" \
    "$separator" \
    "$(jq -rn --arg value "$XLQY_ACCOUNT" '$value|@uri')" \
    "$(jq -rn --arg value "$XLQY_PASSWORD" '$value|@uri')" \
    "$(jq -rn --arg value "$character" '$value|@uri')"
}

wait_for_game() {
  local character=$1
  wait_for "(() => {
    const r = JSON.parse(window.xlqy_render());
    return window.xlqy_ready === true
      && r.frame_rendered === true
      && r.hud?.name === '${character}'
      && r.map?.ready === true
      && r.map?.background?.failed === 0
      && r.map?.background?.loaded === r.map?.background?.expected
      && r.map?.textures?.failed === 0
      && r.player?.sprite_drawn === true
      && r.actor_sprites?.failed === 0
      && r.actor_sprites?.loaded === r.actor_count
      && r.assistant_status_ui?.synchronized === true
      && r.assistant_config_ui?.initialized === true;
  })()"
}

exchange_snapshot() {
  local item_name=$1
  value "JSON.stringify((() => {
    const r = JSON.parse(window.xlqy_render());
    const item = r.inventory_state?.bag?.find(entry => entry.name === '${item_name}');
    return {
      character: r.character_state,
      inventory: r.inventory_state,
      chat: r.chat,
      status: r.assistant_status_ui,
      remaining_quantity: item?.quantity ?? 0,
    };
  })())"
}

one_reward_family() {
  local before=$1
  local after=$2
  local allowed=$3
  jq -er -n --argjson before "$before" --argjson after "$after" --argjson allowed "$allowed" '
    ["exp", "numen", "gold", "fame"]
      | map(select($before.character[.] != $after.character[.])) as $changed
    | if ($changed | length) == 1 and ($allowed | index($changed[0])) != null
      then $changed[0]
      else error("one source reward family expected, got " + ($changed | tojson))
      end'
}

source_script_event_count() {
  local event=$1
  local count
  count=$(rg -c -F "assistant exchange source script ${event}" "$XLQY_SERVER_LOG" || true)
  printf '%s\n' "${count:-0}"
}

wait_for_source_script_event() {
  local event=$1
  local expected=$2
  local deadline=$((SECONDS + 30))
  while (( $(source_script_event_count "$event") < expected )); do
    if (( SECONDS >= deadline )); then
      echo "timed out waiting for source script ${event} #${expected}" >&2
      return 1
    fi
    sleep 0.1
  done
}

open_basic_exchange() {
  if [[ $(value "JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')") != true ]]; then
    pw press k >/dev/null
  fi
  wait_for "JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')"
  if [[ $(value "JSON.parse(window.xlqy_ui_state()).assistant.selected_tab") != 基本设置 ]]; then
    click_semantic assistant.tab.基本设置
  fi
  wait_for "JSON.parse(window.xlqy_ui_state()).assistant.selected_tab === '基本设置'"
  wait_for "(() => {
    const ids = JSON.parse(window.xlqy_render()).semantic_ids ?? [];
    return ids.includes('assistant.exchange.kind')
      && ids.includes('assistant.exchange.start')
      && ids.includes('assistant.exchange.stop');
  })()"
}

select_exchange_kind() {
  local choice_index=$1
  click_semantic assistant.exchange.kind
  wait_for "JSON.parse(window.xlqy_render()).semantic_ids.includes('assistant.exchange.kind.choice.${choice_index}')"
  click_semantic "assistant.exchange.kind.choice.${choice_index}"
}

server_clock() {
  local command=$1
  local status
  status=$(curl -sS -o "$output_dir/server-clock-${command}.txt" -w '%{http_code}' \
    -X POST "${XLQY_SIMULATION_URL}/debug/simulation/${command}")
  [[ $status == 204 ]]
}

advance_server_clock() {
  local milliseconds=$1
  local status
  status=$(curl -sS -o "$output_dir/server-clock-advance-${milliseconds}.txt" -w '%{http_code}' \
    -X POST "${XLQY_SIMULATION_URL}/debug/simulation/advance/${milliseconds}")
  [[ $status == 204 ]]
}

first_source_callback_after_login() {
  # With a paused fixture, the connection's first 100 ms assistant tick
  # initializes its lifetime MainLoopClock. The callback is 1000 ms later.
  advance_server_clock 100
  sleep 0.4
  advance_server_clock 1000
}

resume_on_exit=false
cleanup() {
  if [[ $resume_on_exit == true ]]; then
    curl -sS -o /dev/null -X POST "${XLQY_SIMULATION_URL}/debug/simulation/resume" || true
  fi
  pw close >/dev/null 2>&1 || true
}

"$xlqy_e2e_chrome" start >/dev/null
"$xlqy_e2e_chrome" status >/dev/null
pw open "$(player_url '兑换助手谪仙露')" >/dev/null
trap cleanup EXIT

# Freeze the deterministic world before exercising all three source exchange
# kinds. Each success case uses its real item, original Hangzhou point and
# visible source-layout combo selection.
wait_for_game 兑换助手谪仙露
server_clock pause
resume_on_exit=true

run_success_case() {
  local character=$1
  local item_name=$2
  local choice_index=$3
  local exhausted_text=$4
  local slug=$5
  local allowed_reward_families=$6
  local initial_quantity=$7

  # Arrange
  pw goto "$(player_url "$character")" >/dev/null
  wait_for_game "$character"
  wait_for "(() => {
    const item = JSON.parse(window.xlqy_render()).inventory_state?.bag
      ?.find(entry => entry.name === '${item_name}');
    return item?.quantity === ${initial_quantity};
  })()"
  local before attempts_before completions_before
  before=$(value "JSON.stringify((() => {
    const r = JSON.parse(window.xlqy_render());
    return { character: r.character_state, inventory: r.inventory_state, chat: r.chat };
  })())")
  attempts_before=$(source_script_event_count attempt)
  completions_before=$(source_script_event_count completed)

  # Act
  open_basic_exchange
  select_exchange_kind "$choice_index"
  pw screenshot --filename "$output_dir/exchange-${slug}-selected.png" >/dev/null
  click_semantic assistant.exchange.start
  sleep "${XLQY_COMMAND_SETTLE_SECONDS:-1}"
  # A newly started exchange must not run its script on the command itself or
  # on an intervening 100 ms navigation tick. The first source callback is
  # admitted at t=1100 ms: the session initializes its MainLoopClock on the
  # first t=100 ms tick, then schedules its first source callback 1000 ms later.
  local before_callback
  before_callback=$(exchange_snapshot "$item_name")
  [[ $(jq -r '.remaining_quantity' <<<"$before_callback") == "$initial_quantity" ]]
  advance_server_clock 100
  sleep 0.4
  local early
  early=$(exchange_snapshot "$item_name")
  [[ $(jq -r '.remaining_quantity' <<<"$early") == "$initial_quantity" ]]
  advance_server_clock 1000
  wait_for_source_script_event attempt "$((attempts_before + 1))"
  wait_for_source_script_event completed "$((completions_before + 1))"
  wait_for "(() => {
    const item = JSON.parse(window.xlqy_render()).inventory_state?.bag
      ?.find(entry => entry.name === '${item_name}');
    return (item?.quantity ?? 0) === $((initial_quantity - 1));
  })()"
  local first_callback first_reward
  first_callback=$(exchange_snapshot "$item_name")
  first_reward=$(one_reward_family "$before" "$first_callback" "$allowed_reward_families")

  # The 100 ms tick between source callbacks is intentionally observed after
  # the first script, so a repeated decision cannot hide behind page setup.
  advance_server_clock 100
  sleep 0.4
  local between_callbacks
  between_callbacks=$(exchange_snapshot "$item_name")
  [[ $(jq -r '.remaining_quantity' <<<"$between_callbacks") == "$((initial_quantity - 1))" ]]
  if jq -e --arg text "$exhausted_text" '.chat | any(.text == $text)' <<<"$between_callbacks" >/dev/null; then
    echo "exchange exhausted before its second source callback: ${slug}" >&2
    return 1
  fi
  advance_server_clock 900
  local cooldown_callback='null' second_callback second_reward=''
  if (( initial_quantity == 2 )); then
    # The source client still sends RunTask on this second MainLoop callback.
    # The original 魔魄奖励 script returns when its two-second Spc timer is
    # nonzero, so this is an attempted script but not an accepted reward.
    wait_for_source_script_event attempt "$((attempts_before + 2))"
    wait_for_source_script_event completed "$((completions_before + 2))"
    cooldown_callback=$(exchange_snapshot "$item_name")
    [[ $(jq -r '.remaining_quantity' <<<"$cooldown_callback") == 1 ]]
    jq -en --argjson first "$first_callback" --argjson cooldown "$cooldown_callback" \
      '["exp", "numen", "gold", "fame"]
        | all(.[]; $first.character[.] == $cooldown.character[.])' >/dev/null
    if jq -e --arg text "$exhausted_text" '.chat | any(.text == $text)' <<<"$cooldown_callback" >/dev/null; then
      echo "exchange exhausted during source script cooldown: ${slug}" >&2
      return 1
    fi
    advance_server_clock 1000
    wait_for_source_script_event attempt "$((attempts_before + 3))"
    wait_for_source_script_event completed "$((completions_before + 3))"
    wait_for "(() => {
      const item = JSON.parse(window.xlqy_render()).inventory_state?.bag
        ?.find(entry => entry.name === '${item_name}');
      return item === undefined;
    })()"
    second_callback=$(exchange_snapshot "$item_name")
    second_reward=$(one_reward_family "$first_callback" "$second_callback" "$allowed_reward_families")
    if jq -e --arg text "$exhausted_text" '.chat | any(.text == $text)' <<<"$second_callback" >/dev/null; then
      echo "exchange exhausted before checking both owned items: ${slug}" >&2
      return 1
    fi
    advance_server_clock 1000
  else
    wait_for "JSON.parse(window.xlqy_render()).chat.some(line => line.text === '${exhausted_text}')"
    second_callback=$(exchange_snapshot "$item_name")
  fi

  # Assert
  wait_for "(() => {
    const r = JSON.parse(window.xlqy_render());
    const item = r.inventory_state?.bag?.find(entry => entry.name === '${item_name}');
    return item === undefined
      && r.chat.some(line => line.text === '${exhausted_text}');
  })()"
  local after
  after=$(value "JSON.stringify((() => {
    const r = JSON.parse(window.xlqy_render());
    const before = ${before};
    return {
      character: r.character_state,
      inventory: r.inventory_state,
      chat: r.chat,
      gate: {
        background: r.map.background,
        textures: r.map.textures,
        actor_sprites: r.actor_sprites,
        actor_count: r.actor_count,
        player_sprite_drawn: r.player.sprite_drawn,
      },
    };
  })())")
  pw screenshot --filename "$output_dir/exchange-${slug}-complete.png" >/dev/null
  local attempts_after completions_after expected_attempts
  attempts_after=$(source_script_event_count attempt)
  completions_after=$(source_script_event_count completed)
  expected_attempts=$((initial_quantity == 2 ? 3 : 1))
  [[ $((attempts_after - attempts_before)) == "$expected_attempts" ]]
  [[ $((completions_after - completions_before)) == "$expected_attempts" ]]
  jq -n \
    --argjson before "$before" \
    --argjson before_callback "$before_callback" \
    --argjson early "$early" \
    --argjson first_callback "$first_callback" \
    --argjson between_callbacks "$between_callbacks" \
    --argjson cooldown_callback "$cooldown_callback" \
    --argjson second_callback "$second_callback" \
    --argjson after "$after" \
    --argjson source_script_attempts "$expected_attempts" \
    --arg first_reward "$first_reward" \
    --arg second_reward "$second_reward" \
    '{before: $before, before_callback: $before_callback, early: $early,
      first_callback: $first_callback, between_callbacks: $between_callbacks,
      cooldown_callback: $cooldown_callback, second_callback: $second_callback,
      after: $after, source_script_attempts: $source_script_attempts,
      reward_families: ([$first_reward, $second_reward] | map(select(length > 0)))}'
}

immortal_dew_result=$(run_success_case \
  兑换助手谪仙露 谪仙露 0 '谪仙露已经兑换完毕!' immortal-dew '["exp","numen","gold"]' 1)
demon_soul_result=$(run_success_case \
  兑换助手甲 魔魄 1 '魔魄已经兑换完毕!' demon-soul '["exp","numen","gold"]' 2)
trial_stone_result=$(run_success_case \
  兑换助手试炼石 试炼石 2 '试炼石已经兑换完毕!' trial-stone '["exp","numen","fame"]' 1)

# Source Button5Click switches an already-running Assistant into emSwapItem;
# it does not take Run()'s user-stop branch or clear m_Running. Exercise the
# real two-button transition before the empty-item completion below.
pw goto "$(player_url '兑换助手乙')" >/dev/null
wait_for_game 兑换助手乙
open_basic_exchange
wait_for "JSON.parse(window.xlqy_render()).semantic_ids.includes('assistant.start')"
click_semantic assistant.start
wait_for "JSON.parse(window.xlqy_render()).assistant_status_ui.running === true"
mode_switch_before=$(value "JSON.stringify((() => {
  const r = JSON.parse(window.xlqy_render());
  return {status:r.assistant_status_ui,
    stop_notices:r.chat.filter(line=>line.text==='仙侣助手已经停止了！').length};
})())")
select_exchange_kind 1
click_semantic assistant.exchange.start
wait_for "(() => {
  const r=JSON.parse(window.xlqy_render());
  return r.assistant_status_ui.running===true
    && r.assistant_status_ui.phase==='exchanging'
    && r.semantic_ids.includes('assistant.stop');
})()"
mode_switch_active=$(value "JSON.stringify((() => {
  const r=JSON.parse(window.xlqy_render());
  const before=${mode_switch_before};
  const notices=r.chat.filter(line=>line.text==='仙侣助手已经停止了！').length;
  if (notices!==before.stop_notices
      || r.assistant_status_ui.run_id!==before.status.run_id) {
    throw new Error('exchange falsely stopped or replaced the running source Assistant');
  }
  return {status:r.assistant_status_ui,stop_notices:notices};
})())")
first_source_callback_after_login
wait_for "(() => {
  const r=JSON.parse(window.xlqy_render());
  return r.assistant_status_ui.running===false
    && r.assistant_status_ui.phase==='idle'
    && r.chat.some(line=>line.text==='魔魄已经兑换完毕!');
})()"
mode_switch_after=$(value "JSON.stringify((() => {
  const r=JSON.parse(window.xlqy_render());
  const before=${mode_switch_before};
  const notices=r.chat.filter(line=>line.text==='仙侣助手已经停止了！').length;
  if (notices!==before.stop_notices || r.assistant_status_ui.stop_reason!=='none') {
    throw new Error('exchange completion projected a user stop');
  }
  return {status:r.assistant_status_ui,stop_notices:notices};
})())")

# Arrange / Act / Assert: no source item stops immediately with the original
# exact exhausted text and cannot fabricate a reward.
pw goto "$(player_url '兑换助手乙')" >/dev/null
wait_for_game 兑换助手乙
empty_before=$(value "JSON.stringify(JSON.parse(window.xlqy_render()).character_state)")
open_basic_exchange
select_exchange_kind 1
click_semantic assistant.exchange.start
sleep "${XLQY_COMMAND_SETTLE_SECONDS:-1}"
first_source_callback_after_login
wait_for "JSON.parse(window.xlqy_render()).chat.some(line => line.text === '魔魄已经兑换完毕!')"
empty_after=$(value "JSON.stringify((() => {
  const r = JSON.parse(window.xlqy_render());
  const before = ${empty_before};
  if (['exp', 'numen', 'gold', 'fame'].some(key => r.character_state[key] !== before[key])) {
    throw new Error('empty exchange fabricated a reward');
  }
  return { character: r.character_state, inventory: r.inventory_state, chat: r.chat };
})())")

# Arrange / Act / Assert: an owned source item on another map remains owned and
# the exact original Hangzhou-only warning is shown.
pw goto "$(player_url '兑换助手丙')" >/dev/null
wait_for_game 兑换助手丙
open_basic_exchange
select_exchange_kind 1
click_semantic assistant.exchange.start
sleep "${XLQY_COMMAND_SETTLE_SECONDS:-1}"
first_source_callback_after_login
wait_for "JSON.parse(window.xlqy_render()).chat.some(line => line.text === '回到杭州城才可以兑换!')"
wrong_map_after=$(value "JSON.stringify((() => {
  const r = JSON.parse(window.xlqy_render());
  const item = r.inventory_state?.bag?.find(entry => entry.name === '魔魄');
  if (item?.quantity !== 1) throw new Error('wrong-map exchange consumed the source item');
  return { character: r.character_state, inventory: r.inventory_state, chat: r.chat };
})())")
pw screenshot --filename "$output_dir/exchange-wrong-map.png" >/dev/null

# Arrange / Act / Assert: Button6Click is an independent source event. With
# the controlled clock paused, begin outside the source rectangle, wait for the
# source DoRun plan, and stop before advancing time. Button6Click clears
# emSwapItem but does not cancel that already-issued DoRun, so arrival must not
# consume the item or fabricate any reward.
pw goto "$(player_url '兑换助手停止')" >/dev/null
wait_for_game 兑换助手停止
wait_for "(() => {
  const item = JSON.parse(window.xlqy_render()).inventory_state?.bag
    ?.find(entry => entry.name === '魔魄');
  return item?.quantity === 1;
})()"
manual_stop_before=$(value "JSON.stringify((() => {
  const r = JSON.parse(window.xlqy_render());
  return { character: r.character_state, inventory: r.inventory_state };
})())")
manual_stop_transport_baseline=$(value "window.xlqy_transport_history(0)")
manual_stop_transport_seq=$(jq -r '.latest' <<<"$manual_stop_transport_baseline")
open_basic_exchange
select_exchange_kind 1
click_semantic assistant.exchange.start
sleep "${XLQY_COMMAND_SETTLE_SECONDS:-1}"
first_source_callback_after_login
wait_for "(() => {
  const history = JSON.parse(window.xlqy_transport_history(${manual_stop_transport_seq}));
  return history.events.some(event => event.event === 'motion_plan'
    && event.id === 'entity/player/兑换助手停止');
})()"
click_semantic assistant.exchange.stop
sleep "${XLQY_COMMAND_SETTLE_SECONDS:-1}"
advance_server_clock 10000
wait_for "(() => {
  const r = JSON.parse(window.xlqy_render());
  const item = r.inventory_state?.bag?.find(entry => entry.name === '魔魄');
  const history = JSON.parse(window.xlqy_transport_history(${manual_stop_transport_seq}));
  return item?.quantity === 1
    && history.events.some(event => event.event === 'motion_plan'
      && event.id === 'entity/player/兑换助手停止')
    && history.events.some(event => event.event === 'motion_stopped'
      && event.id === 'entity/player/兑换助手停止'
      && event.reason === 'arrived');
})()"
manual_stop_after=$(value "JSON.stringify((() => {
  const r = JSON.parse(window.xlqy_render());
  const before = ${manual_stop_before};
  const history = JSON.parse(window.xlqy_transport_history(${manual_stop_transport_seq}));
  for (const key of ['exp', 'numen', 'gold', 'fame']) {
    if (r.character_state[key] !== before.character[key]) {
      throw new Error('manual exchange stop fabricated reward family ' + key);
    }
  }
  return { character: r.character_state, inventory: r.inventory_state, transport: history };
})())")
pw screenshot --filename "$output_dir/exchange-manual-stop.png" >/dev/null

jq -n \
  --argjson immortal_dew_result "$immortal_dew_result" \
  --argjson demon_soul_result "$demon_soul_result" \
  --argjson trial_stone_result "$trial_stone_result" \
  --argjson mode_switch_before "$mode_switch_before" \
  --argjson mode_switch_active "$mode_switch_active" \
  --argjson mode_switch_after "$mode_switch_after" \
  --argjson empty_after "$empty_after" \
  --argjson wrong_map_after "$wrong_map_after" \
  --argjson manual_stop_before "$manual_stop_before" \
  --argjson manual_stop_after "$manual_stop_after" \
  '{
    passed: true,
    scenario: "source Assistant.cpp exchange helper",
    cases: {
      immortal_dew_reward: $immortal_dew_result,
      demon_soul_reward: $demon_soul_result,
      trial_stone_reward: $trial_stone_result,
      running_to_exchange: {before: $mode_switch_before, active: $mode_switch_active, after: $mode_switch_after},
      exhausted: $empty_after,
      wrong_map: $wrong_map_after,
      manual_stop: {before: $manual_stop_before, after: $manual_stop_after}
    }
  }' > "$output_dir/report.json"

server_clock resume
resume_on_exit=false
echo "$output_dir/report.json"
