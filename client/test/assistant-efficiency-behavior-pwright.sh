#!/usr/bin/env bash
set -euo pipefail
# Browser E2E: Docker headless Chromium (docs/e2e-headless-chrome.md).
xlqy_e2e_chrome="$(cd "$(dirname "$0")/../.." && pwd)/tools/e2e/headless-chrome.sh"
xlqy_cdp_url="${XLQY_CDP_URL:-http://127.0.0.1:9223}"

: "${XLQY_PLAYER_URL:?set XLQY_PLAYER_URL to the isolated assistant-efficiency player URL}"
: "${XLQY_SIMULATION_URL:?set XLQY_SIMULATION_URL to the debug simulation HTTP origin}"

output_dir=${XLQY_BROWSER_OUTPUT:-artifacts/assistant-efficiency-behavior-pwright/latest}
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
  pw wait-until "$1" --timeout "${XLQY_READY_TIMEOUT_MS:-120000}" >/dev/null
}

point() {
  local semantic_id=$1
  local edge=${2:-center}
  value "(() => {
    const node = (JSON.parse(window.xlqy_render()).ui_trace?.nodes ?? [])
      .find(entry => entry.id === '${semantic_id}');
    if (!node?.visible || !node.rect) throw new Error('missing ${semantic_id}');
    const canvas = document.querySelector('#game').getBoundingClientRect();
    const scale = Math.min(canvas.width / 800, canvas.height / 600);
    const logicalX = '${edge}' === 'right'
      ? (node.rect.x + node.rect.width - 800) / 100
      : (node.rect.x + node.rect.width / 2) / 100;
    const logicalY = (node.rect.y + node.rect.height / 2) / 100;
    return [
      Math.round(canvas.left + (canvas.width - 800 * scale) / 2 + logicalX * scale),
      Math.round(canvas.top + (canvas.height - 600 * scale) / 2 + logicalY * scale),
    ];
  })()"
}

click_semantic() {
  local semantic_id=$1
  local edge=${2:-center}
  local coordinates
  coordinates=$(point "$semantic_id" "$edge")
  pw click-at "$(jq -r '.[0]' <<<"$coordinates")" "$(jq -r '.[1]' <<<"$coordinates")" >/dev/null
}

open_assistant() {
  if [[ $(value "JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')") != true ]]; then
    pw press k >/dev/null
  fi
  wait_for "JSON.parse(window.xlqy_ui_state()).open.includes('Assistant')"
}

select_interval() {
  local seconds=$1
  local index
  case "$seconds" in
    10) index=0 ;;
    20) index=1 ;;
    30) index=2 ;;
    60) index=3 ;;
    90) index=4 ;;
    120) index=5 ;;
    180) index=6 ;;
    300) index=7 ;;
    *) echo "unsupported source interval: $seconds" >&2; return 1 ;;
  esac
  click_semantic assistant.efficiency.interval.choices right
  wait_for "JSON.parse(window.xlqy_render()).semantic_ids.includes('assistant.efficiency.interval.choice.${index}')"
  click_semantic "assistant.efficiency.interval.choice.${index}"
}

server_clock() {
  local command=$1
  local status
  status=$(curl -sS -o "$output_dir/server-clock-${command}.txt" -w '%{http_code}' \
    -X POST "${XLQY_SIMULATION_URL}/debug/simulation/${command}")
  [[ $status == 204 ]]
}

advance_clock() {
  local milliseconds=$1
  local status
  status=$(curl -sS -o "$output_dir/server-clock-advance.txt" -w '%{http_code}' \
    -X POST "${XLQY_SIMULATION_URL}/debug/simulation/advance/${milliseconds}")
  [[ $status == 204 ]]
  # The server clock is authoritative for assistant decisions. Leave the
  # browser presentation clock live so real pointer controls remain usable.
  sleep 0.05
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
pw open "$XLQY_PLAYER_URL" >/dev/null
trap cleanup EXIT

# Arrange: require the actual rendered game, the exact isolated item instance,
# and the server-authored version-11 assistant configuration before acting.
wait_for "(() => { const r=JSON.parse(window.xlqy_render()); return window.xlqy_ready === true && r.frame_rendered === true && r.map?.ready === true && r.map.background?.failed === 0 && r.map.textures?.failed === 0 && r.player?.sprite_drawn === true && r.actor_sprites?.failed === 0 && r.assistant_status_ui?.synchronized === true && r.assistant_config_ui?.initialized === true && r.assistant_config_ui?.config_version === 13; })()"
wait_for "(() => { const item=JSON.parse(window.xlqy_render()).inventory_state?.bag?.find(item => item.index === 0); return item?.name === '随机传送符' && item.quantity === 2 && item.icon === 'item-visual/9526c3c9198117ae'; })()"

pw press e >/dev/null
wait_for "JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')"
wait_for "(() => { const icon=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(node => node.id === 'inventory.bag.0.icon'); return icon?.visible === true && icon.components?.image_asset_state === 'Loaded' && icon.paint?.some(paint => paint.asset_id === 'item-visual/9526c3c9198117ae'); })()"
pw press e >/dev/null
wait_for "!JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')"

before=$(value "JSON.stringify((() => { const r=JSON.parse(window.xlqy_render()); return { position:r.player.confirmed, quantity:r.inventory_state.bag.find(item => item.index === 0).quantity, action_seq:r.last_action_seq, action_history:JSON.parse(window.xlqy_action_history(0)), statistics:r.assistant_status_ui.statistics, gate:{ background:r.map.background, textures:r.map.textures, actor_sprites:r.actor_sprites, actor_count:r.actor_count, player_sprite_drawn:r.player.sprite_drawn } }; })())")
before_position_x=$(jq -r '.position[0]' <<<"$before")
before_position_y=$(jq -r '.position[1]' <<<"$before")

# Act: use only the visible source-style assistant controls. Combat activity is
# required by the original AutoRandom predicate; a stationary city has no
# combat target, so the ten-second efficiency window must use the charm.
open_assistant
if [[ $(value "JSON.parse(window.xlqy_render()).assistant_config_ui.draft_activities.some(activity => activity.kind === 'combat' && activity.enabled)") != true ]]; then
  click_semantic assistant.activity.4.toggle
fi
click_semantic 'assistant.tab.保护助手'
wait_for "JSON.parse(window.xlqy_ui_state()).assistant.selected_tab === '保护助手'"
if [[ $(value "JSON.parse(window.xlqy_render()).assistant_config_ui.draft_efficiency.interval_seconds") != 10 ]]; then
  select_interval 10
fi
if [[ $(value "JSON.parse(window.xlqy_render()).assistant_config_ui.draft_efficiency.enabled") != true ]]; then
  click_semantic assistant.efficiency.enabled
fi
revision=$(value "JSON.parse(window.xlqy_render()).assistant_config_ui.server_revision")
click_semantic assistant.save
wait_for "(() => { const c=JSON.parse(window.xlqy_render()).assistant_config_ui; return c.server_revision > ${revision} && c.saving === false && c.dirty === false && c.saved_efficiency.enabled === true && c.saved_efficiency.interval_seconds === 10 && c.saved_activities.some(activity => activity.kind === 'combat' && activity.enabled); })()"

open_assistant
if [[ $(value "JSON.parse(window.xlqy_render()).assistant_status_ui.running") != true ]]; then
  wait_for "JSON.parse(window.xlqy_render()).semantic_ids.includes('assistant.start')"
  click_semantic assistant.start
fi
wait_for "JSON.parse(window.xlqy_render()).assistant_status_ui.running === true"
server_clock pause
resume_on_exit=true

teleported=false
for _ in {1..30}; do
  advance_clock 1000
  if [[ $(value "(() => { const r=JSON.parse(window.xlqy_render()); const item=r.inventory_state.bag.find(item => item.index === 0); const used=JSON.parse(window.xlqy_action_history(0)).events.some(event => event.kind === 'item_use' && event.result === 'accepted' && event.item_name === '随机传送符' && event.quantity === 1); return item?.quantity === 1 && used && (r.player.confirmed[0] !== ${before_position_x} || r.player.confirmed[1] !== ${before_position_y}); })()") == true ]]; then
    teleported=true
    break
  fi
done

# Assert: the ordinary item-use result, inventory mutation, authoritative
# relocation, source wait recovery, and settled player pose must all agree.
wait_for "(() => { const r=JSON.parse(window.xlqy_render()); const item=r.inventory_state.bag.find(item => item.index === 0); const used=JSON.parse(window.xlqy_action_history(0)).events.some(event => event.kind === 'item_use' && event.result === 'accepted' && event.item_name === '随机传送符' && event.quantity === 1); return ${teleported} && item?.quantity === 1 && used && (r.player.confirmed[0] !== ${before_position_x} || r.player.confirmed[1] !== ${before_position_y}) && r.player.moving === false && r.player.run_active === false; })()"

recovered=false
for _ in {1..10}; do
  if [[ $(value "JSON.parse(window.xlqy_render()).assistant_status_ui.phase !== 'suspended'") == true ]]; then
    recovered=true
    break
  fi
  advance_clock 1000
done
[[ $recovered == true ]]

wait_for "JSON.parse(window.xlqy_render()).semantic_ids.includes('assistant.stop')"
click_semantic assistant.stop
wait_for "JSON.parse(window.xlqy_render()).assistant_status_ui.running === false"
click_semantic 'assistant.tab.助手统计'
wait_for "JSON.parse(window.xlqy_ui_state()).assistant.selected_tab === '助手统计'"
click_semantic assistant.statistics.refresh
wait_for "JSON.parse(window.xlqy_render()).assistant_status_ui.statistics.named_uses.some(entry => entry.name === '随机传送符' && entry.amount === 1)"
pw press e >/dev/null
wait_for "JSON.parse(window.xlqy_ui_state()).open.includes('Inventory')"
pw screenshot --filename "$output_dir/assistant-efficiency-behavior.png" >/dev/null

after=$(value "JSON.stringify((() => { const r=JSON.parse(window.xlqy_render()); return { position:r.player.confirmed, quantity:r.inventory_state.bag.find(item => item.index === 0).quantity, player_action:r.player.action, action_history:JSON.parse(window.xlqy_action_history(0)), statistics:r.assistant_status_ui.statistics, config:r.assistant_config_ui.saved_efficiency, activities:r.assistant_config_ui.saved_activities, gate:{ background:r.map.background, textures:r.map.textures, actor_sprites:r.actor_sprites, actor_count:r.actor_count, player_sprite_drawn:r.player.sprite_drawn }, inventory_icon:r.ui_trace.nodes.find(node => node.id === 'inventory.bag.0.icon') }; })())")

jq -n --argjson before "$before" --argjson after "$after" '{
  passed: true,
  scenario: "source AutoRandom efficiency protection",
  before: $before,
  after: $after
}' > "$output_dir/report.json"

server_clock resume
resume_on_exit=false
echo "$output_dir/report.json"
